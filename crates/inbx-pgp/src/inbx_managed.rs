//! Pure-Rust PGP backend using the `pgp` (rpgp) crate.
//!
//! Keys are stored as ASCII-armored files in a per-account directory, and read
//! from the one the accounts used to share as well (see [`KeyDirs`]):
//!   `<managed_dir>/<fingerprint>.pub.asc`  — public key
//!   `<managed_dir>/<fingerprint>.sec.asc`  — secret key, locked with a passphrase

use std::{
    io::BufReader,
    path::{
        Path,
        PathBuf,
    },
};

use pgp::{
    composed::{
        ArmorOptions,
        Deserializable,
        DetachedSignature,
        Esk,
        Message,
        MessageBuilder,
        SignedSecretKey,
    },
    crypto::{
        hash::HashAlgorithm,
        sym::SymmetricKeyAlgorithm,
    },
    types::{
        KeyDetails,
        Password,
        Timestamp,
    },
};
use rand::thread_rng;

use crate::{
    ArmoredKey,
    Ciphertext,
    KeyDirs,
    KeyId,
    KeySource,
    Plaintext,
    Signature,
    VerifyResult,
    error::{
        Error,
        Result,
    },
    secret_key::{
        has_plain_part,
        is_locked,
        kept_passphrase,
        lock,
        opens,
        staged,
    },
    usable::encryption_key,
};

pub use crate::secret_key::{
    protect,
    remember_passphrase,
};

/// Asks the user for the passphrase of the key with this fingerprint.
type PassphrasePrompt = Box<dyn Fn(&str) -> std::io::Result<String> + Send + Sync>;

/// The one public key in `armored`. Reading only the first of several would
/// leave recipients out.
fn sole_public_key(armored: &str) -> Result<pgp::composed::SignedPublicKey> {
    let refused =
        || Error::Rpgp("recipient key refused, it does not hold exactly one key".to_string());
    // A second armored block would not be read at all.
    if armored.matches("-----BEGIN PGP").count() != 1 {
        return Err(refused());
    }
    let (mut keys, _) = pgp::composed::SignedPublicKey::from_armor_many(armored.as_bytes())
        .map_err(|e| Error::Rpgp(e.to_string()))?;
    let key = keys
        .next()
        .ok_or_else(refused)?
        .map_err(|e| Error::Rpgp(e.to_string()))?;
    if keys.next().is_some() {
        return Err(refused());
    }
    Ok(key)
}

/// Backend that stores keys in a local directory and uses rpgp for all crypto.
pub struct InbxManagedSource {
    pub managed_dir: PathBuf,
    shared_dir: Option<PathBuf>,
    prompt: Option<PassphrasePrompt>,
}

impl InbxManagedSource {
    pub fn new(managed_dir: PathBuf) -> Self {
        Self {
            managed_dir,
            shared_dir: None,
            prompt: None,
        }
    }

    /// Keys of `dirs.own` and `dirs.shared`. A file in both is read from
    /// `own`, while [`KeySource::list_keys`] puts the keys of `shared` first.
    pub fn in_dirs(dirs: &KeyDirs) -> Self {
        Self {
            shared_dir: dirs.shared.clone(),
            ..Self::new(dirs.own.clone())
        }
    }

    /// Call `prompt` with a key's fingerprint when the keyring has no
    /// passphrase that opens it.
    pub fn with_passphrase_prompt(
        mut self,
        prompt: impl Fn(&str) -> std::io::Result<String> + Send + Sync + 'static,
    ) -> Self {
        self.prompt = Some(Box::new(prompt));
        self
    }

    fn dirs(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(self.managed_dir.as_path()).chain(self.shared_dir.as_deref())
    }

    /// The first file called `name` in the key directories.
    fn find(&self, name: &str) -> Option<PathBuf> {
        self.dirs()
            .map(|dir| dir.join(name))
            .find(|path| path.exists())
    }

    /// Load all secret keys found in the key directories (*.sec.asc), each
    /// once: of two copies, the account's own directory wins. Keys of the
    /// shared directory come first: without `pgp.key_fingerprint` the first key
    /// signs, and 0.8.0 and older read that directory only.
    fn all_secret_keys(&self) -> Result<Vec<(String, SignedSecretKey)>> {
        let files = self.secret_key_files()?;
        let shared: std::collections::HashSet<String> = files
            .iter()
            .filter(|(path, _)| path.parent() == self.shared_dir.as_deref())
            .map(|(_, key)| key.primary_key.fingerprint().to_string())
            .collect();
        let mut seen = std::collections::HashSet::new();
        let mut keys: Vec<(String, SignedSecretKey)> = files
            .into_iter()
            .map(|(_, key)| (key.primary_key.fingerprint().to_string(), key))
            .filter(|(fingerprint, _)| seen.insert(fingerprint.clone()))
            .collect();
        // Stable, so each directory keeps the order it is read in.
        keys.sort_by_key(|(fingerprint, _)| !shared.contains(fingerprint));
        Ok(keys)
    }

    /// Every secret key file in the key directories, with the key read from it.
    fn secret_key_files(&self) -> Result<Vec<(PathBuf, SignedSecretKey)>> {
        let mut keys = Vec::new();
        let entries = self
            .dirs()
            .filter_map(|dir| std::fs::read_dir(dir).ok())
            .flat_map(|entries| entries.flatten());
        for entry in entries {
            let path = entry.path();
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();

            if !name.ends_with(".sec.asc") {
                continue;
            }

            match pgp::composed::SignedSecretKey::from_armor_file(&path) {
                Ok((key, _)) => keys.push((path, key)),
                Err(e) => {
                    tracing::warn!("failed to parse secret key {}: {e}", path.display());
                }
            }
        }
        Ok(keys)
    }

    fn load_secret_key(&self, key: &KeyId) -> Result<pgp::composed::SignedSecretKey> {
        if let Some(path) = self.find(&format!("{}.sec.asc", key.0)) {
            let (k, _) = pgp::composed::SignedSecretKey::from_armor_file(&path)
                .map_err(|e| Error::Rpgp(e.to_string()))?;
            return Ok(k);
        }
        // Try searching by fingerprint substring.
        let all = self.all_secret_keys()?;
        for (fpr, k) in all {
            if fpr.to_lowercase().contains(&key.0.to_lowercase()) {
                return Ok(k);
            }
        }
        Err(Error::KeyNotFound(key.0.clone()))
    }

    /// The secret key files with a part that has no passphrase, which
    /// [`protect`] locks.
    pub fn unprotected_keys(&self) -> Result<Vec<(KeyId, PathBuf)>> {
        Ok(self
            .secret_key_files()?
            .into_iter()
            .filter(|(_, key)| has_plain_part(key))
            .map(|(path, key)| (KeyId(key.primary_key.fingerprint().to_string()), path))
            .collect())
    }

    /// Whether a part of the key that `key` names has no passphrase.
    pub fn is_unprotected(&self, key: &KeyId) -> Result<bool> {
        Ok(has_plain_part(&self.load_secret_key(key)?))
    }

    /// Whether the keyring holds the passphrase that opens `key`.
    pub fn keyring_opens(&self, key: &KeyId) -> Result<bool> {
        let key = self.load_secret_key(key)?;
        let kept = kept_passphrase(&key.primary_key.fingerprint().to_string())?;
        Ok(kept.is_some_and(|kept| opens(&key, &Password::from(kept.as_str()))))
    }

    /// Fail unless `passphrase` opens `key`.
    pub fn check_passphrase(&self, key: &KeyId, passphrase: &str) -> Result<()> {
        let secret = self.load_secret_key(key)?;
        if opens(&secret, &Password::from(passphrase)) {
            Ok(())
        } else {
            Err(Error::PassphraseWrong {
                fingerprint: key.0.clone(),
            })
        }
    }

    /// What opens `key`: nothing for a key without a passphrase, else the
    /// keyring's, else what the user types.
    fn passphrase(&self, fingerprint: &str, key: &SignedSecretKey) -> Result<Password> {
        if !is_locked(key) {
            return Ok(Password::empty());
        }
        let wrong = || Error::PassphraseWrong {
            fingerprint: fingerprint.to_owned(),
        };
        let kept = kept_passphrase(fingerprint);
        if let Ok(Some(kept)) = &kept {
            let kept = Password::from(kept.as_str());
            if opens(key, &kept) {
                return Ok(kept);
            }
        }
        if let Some(prompt) = &self.prompt {
            let typed = Password::from(prompt(fingerprint)?);
            return if opens(key, &typed) {
                Ok(typed)
            } else {
                Err(wrong())
            };
        }
        Err(match kept {
            Ok(Some(_)) => wrong(),
            Ok(None) => Error::PassphraseMissing {
                fingerprint: fingerprint.to_owned(),
            },
            Err(e) => e,
        })
    }
}

/// Whether one of `esks` may be for `key`.
fn is_addressed(esks: &[Esk], key: &SignedSecretKey) -> bool {
    esks.iter().any(|esk| match esk {
        Esk::PublicKeyEncryptedSessionKey(esk) => {
            esk.match_identity(key.primary_key.public_key())
                || key
                    .secret_subkeys
                    .iter()
                    .any(|subkey| esk.match_identity(subkey.key.public_key()))
        }
        Esk::SymKeyEncryptedSessionKey(_) => false,
    })
}

#[async_trait::async_trait]
impl KeySource for InbxManagedSource {
    async fn list_keys(&self) -> Result<Vec<(KeyId, String)>> {
        let mut result = Vec::new();
        let all = self.all_secret_keys()?;
        for (fpr, key) in all {
            let uid = key
                .details
                .users
                .first()
                .and_then(|u| u.id.as_str())
                .map(|s| s.to_owned())
                .unwrap_or_default();
            result.push((KeyId(fpr), uid));
        }
        Ok(result)
    }

    async fn export_public(&self, key: &KeyId) -> Result<ArmoredKey> {
        // Try loading from a pre-exported .pub.asc file first.
        if let Some(pub_path) = self.find(&format!("{}.pub.asc", key.0)) {
            let raw = std::fs::read_to_string(&pub_path)?;
            return Ok(ArmoredKey(raw));
        }
        // Derive from secret key.
        let skey = self.load_secret_key(key)?;
        let pubkey = skey.to_public_key();
        let armor = pubkey
            .to_armored_string(ArmorOptions::default())
            .map_err(|e| Error::Rpgp(e.to_string()))?;
        Ok(ArmoredKey(armor))
    }

    async fn sign_detached(&self, key: &KeyId, data: &[u8]) -> Result<Signature> {
        let skey = self.load_secret_key(key)?;
        let fpr = skey.primary_key.fingerprint().to_string();
        let pw = self.passphrase(&fpr, &skey)?;

        let mut rng = thread_rng();
        let sig = DetachedSignature::sign_binary_data(
            &mut rng,
            &skey.primary_key,
            &pw,
            HashAlgorithm::Sha256,
            data,
        )
        .map_err(|e| Error::Rpgp(e.to_string()))?;

        let sig_bytes = sig
            .to_armored_bytes(ArmorOptions::default())
            .map_err(|e| Error::Rpgp(e.to_string()))?;

        Ok(Signature(sig_bytes))
    }

    async fn verify_detached(
        &self,
        signer_pubkey: &ArmoredKey,
        data: &[u8],
        sig: &Signature,
    ) -> Result<VerifyResult> {
        let (pubkey, _) = pgp::composed::SignedPublicKey::from_armor_single(BufReader::new(
            signer_pubkey.0.as_bytes(),
        ))
        .map_err(|e| Error::Rpgp(e.to_string()))?;

        let (det_sig, _) = DetachedSignature::from_armor_single(BufReader::new(sig.0.as_slice()))
            .map_err(|e| Error::Rpgp(e.to_string()))?;

        match det_sig.verify(&pubkey.primary_key, data) {
            Ok(()) => {
                let fpr = pubkey.primary_key.fingerprint().to_string();
                let uid = pubkey
                    .details
                    .users
                    .first()
                    .and_then(|u| u.id.as_str())
                    .map(|s| s.to_owned());
                // Extract creation time from the signature's subpackets.
                let created = det_sig.signature.config().and_then(|c| {
                    c.hashed_subpackets.iter().find_map(|sp| {
                        if let pgp::packet::SubpacketData::SignatureCreationTime(t) = &sp.data {
                            Some(t.as_secs() as i64)
                        } else {
                            None
                        }
                    })
                });
                Ok(VerifyResult {
                    valid: true,
                    signer_fingerprint: Some(fpr),
                    signer_uid: uid,
                    created_unix: created,
                })
            }
            Err(_) => Ok(VerifyResult {
                valid: false,
                signer_fingerprint: None,
                signer_uid: None,
                created_unix: None,
            }),
        }
    }

    async fn encrypt_to(
        &self,
        recipient_pubkeys: &[ArmoredKey],
        hidden_pubkeys: &[ArmoredKey],
        plaintext: &[u8],
    ) -> Result<Ciphertext> {
        let mut rng = thread_rng();
        // `from_bytes` requires owned data (Into<Bytes>).
        let plaintext_owned: Vec<u8> = plaintext.to_vec();

        let mut builder = MessageBuilder::from_bytes("", plaintext_owned)
            .seipd_v1(&mut rng, SymmetricKeyAlgorithm::AES256);

        let recipients = recipient_pubkeys.iter().map(|key| (key, false));
        let hidden = hidden_pubkeys.iter().map(|key| (key, true));
        for (armored, hide) in recipients.chain(hidden) {
            let pubkey = sole_public_key(&armored.0)?;

            match (encryption_key(&pubkey, Timestamp::now())?, hide) {
                (Some(sk), false) => builder.encrypt_to_key(&mut rng, &sk.key),
                (Some(sk), true) => builder.encrypt_to_key_anonymous(&mut rng, &sk.key),
                (None, false) => builder.encrypt_to_key(&mut rng, &pubkey),
                (None, true) => builder.encrypt_to_key_anonymous(&mut rng, &pubkey),
            }
            .map_err(|e| Error::Rpgp(e.to_string()))?;
        }

        let ciphertext = builder
            .to_vec(&mut rng)
            .map_err(|e| Error::Rpgp(e.to_string()))?;

        Ok(Ciphertext(ciphertext))
    }

    async fn decrypt(&self, ciphertext: &Ciphertext) -> Result<(Plaintext, VerifyResult)> {
        let all_keys = self.all_secret_keys()?;
        if all_keys.is_empty() {
            return Err(Error::KeyNotFound("no managed keys found".into()));
        }

        let esks = match Message::from_bytes(ciphertext.0.as_slice())
            .map_err(|e| Error::Rpgp(e.to_string()))?
        {
            Message::Encrypted { esk, .. } => Some(esk),
            _ => None,
        };

        // Try each secret key until one decrypts successfully.
        let mut locked = None;
        for (fpr, skey) in &all_keys {
            // No passphrase is asked for a key the message is not for.
            if esks.as_ref().is_some_and(|esks| !is_addressed(esks, skey)) {
                continue;
            }
            let pw = match self.passphrase(fpr, skey) {
                Ok(pw) => pw,
                Err(e) => {
                    locked = Some(e);
                    continue;
                }
            };
            // Re-parse from bytes each attempt (Message is not Clone).
            let message = Message::from_bytes(ciphertext.0.as_slice())
                .map_err(|e| Error::Rpgp(e.to_string()))?;
            match message.decrypt(&pw, skey) {
                Ok(mut decrypted) => {
                    let plain = decrypted.as_data_vec().map_err(Error::Io)?;
                    return Ok((
                        Plaintext(plain),
                        VerifyResult {
                            valid: false,
                            signer_fingerprint: None,
                            signer_uid: None,
                            created_unix: None,
                        },
                    ));
                }
                Err(_) => continue,
            }
        }

        Err(locked
            .unwrap_or_else(|| Error::GpgFailed("no matching key found for decryption".into())))
    }
}

/// Generate an Ed25519 primary key + X25519 encryption subkey in `managed_dir`,
/// locked with `passphrase`, and return `(KeyId(fingerprint), path_to_sec_key)`.
/// `None` writes a key without one, which inbx never asks for.
/// [`remember_passphrase`] keeps the passphrase in the keyring.
///
/// # Errors
///
/// When the passphrase is empty, or the key can't be made or written.
pub async fn keygen(
    managed_dir: &Path,
    name: &str,
    email: &str,
    passphrase: Option<&str>,
) -> Result<(KeyId, PathBuf)> {
    use pgp::composed::{
        EncryptionCaps,
        KeyType,
        SecretKeyParamsBuilder,
        SubkeyParamsBuilder,
    };
    use smallvec::smallvec;

    if passphrase == Some("") {
        return Err(Error::PassphraseEmpty);
    }
    std::fs::create_dir_all(managed_dir)?;

    let uid = format!("{name} <{email}>");
    let mut rng = thread_rng();

    let key_params = SecretKeyParamsBuilder::default()
        .key_type(KeyType::Ed25519)
        .can_sign(true)
        .can_certify(true)
        .primary_user_id(uid)
        .preferred_symmetric_algorithms(smallvec![SymmetricKeyAlgorithm::AES256])
        .preferred_hash_algorithms(smallvec![HashAlgorithm::Sha256])
        .subkey(
            SubkeyParamsBuilder::default()
                .key_type(KeyType::X25519)
                .can_encrypt(EncryptionCaps::All)
                .build()
                .map_err(|e| Error::Rpgp(e.to_string()))?,
        )
        .build()
        .map_err(|e| Error::Rpgp(e.to_string()))?;

    let mut secret_key = key_params
        .generate(&mut rng)
        .map_err(|e| Error::Rpgp(e.to_string()))?;
    if let Some(passphrase) = passphrase {
        lock(&mut secret_key, passphrase)?;
    }

    let fingerprint = secret_key.primary_key.fingerprint().to_string();

    // The secret key first: a public key without it would be one to which mail
    // can be encrypted and never read.
    let sec_path = managed_dir.join(format!("{fingerprint}.sec.asc"));
    let sec_armor = secret_key
        .to_armored_string(ArmorOptions::default())
        .map_err(|e| Error::Rpgp(e.to_string()))?;
    staged(&sec_path, sec_armor.as_bytes())?
        .persist(&sec_path)
        .map_err(|e| Error::Io(e.error))?;

    let pub_path = managed_dir.join(format!("{fingerprint}.pub.asc"));
    let pub_key = secret_key.to_public_key();
    let pub_armor = pub_key
        .to_armored_string(ArmorOptions::default())
        .map_err(|e| Error::Rpgp(e.to_string()))?;
    std::fs::write(&pub_path, &pub_armor)?;

    Ok((KeyId(fingerprint), sec_path))
}
