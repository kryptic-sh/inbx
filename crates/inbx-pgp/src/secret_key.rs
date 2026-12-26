//! How inbx-managed secret keys are locked and kept on disk.

use std::{
    io::Write as _,
    path::Path,
};

use pgp::{
    composed::{
        ArmorOptions,
        Deserializable,
        SignedSecretKey,
    },
    types::{
        KeyDetails,
        Password,
    },
};
use rand::thread_rng;
use tempfile::NamedTempFile;

use crate::{
    KeyId,
    error::{
        Error,
        Result,
    },
};

/// The keyring service of the passphrases, one entry per fingerprint.
const KEYRING_SERVICE: &str = "inbx-pgp";

/// Lock every secret part of `key` that has no passphrase. A part that has one
/// must open with `passphrase`, so that it opens the whole key.
pub(crate) fn lock(key: &mut SignedSecretKey, passphrase: &str) -> Result<()> {
    let passphrase = Password::from(passphrase);
    if !opens(key, &passphrase) {
        return Err(Error::PassphraseWrong {
            fingerprint: key.primary_key.fingerprint().to_string(),
        });
    }
    if !key.primary_key.secret_params().is_encrypted() {
        key.primary_key
            .set_password(thread_rng(), &passphrase)
            .map_err(|e| Error::Rpgp(e.to_string()))?;
    }
    for subkey in &mut key.secret_subkeys {
        if !subkey.key.secret_params().is_encrypted() {
            subkey
                .key
                .set_password(thread_rng(), &passphrase)
                .map_err(|e| Error::Rpgp(e.to_string()))?;
        }
    }
    Ok(())
}

/// Whether any secret part of `key` is stored without a passphrase.
pub(crate) fn has_plain_part(key: &SignedSecretKey) -> bool {
    !key.primary_key.secret_params().is_encrypted()
        || key
            .secret_subkeys
            .iter()
            .any(|subkey| !subkey.key.secret_params().is_encrypted())
}

/// The one secret key in `path`. Reading only the first of several would drop
/// the others when the file is rewritten.
fn sole_secret_key(path: &Path) -> Result<SignedSecretKey> {
    let armored = std::fs::read_to_string(path)?;
    let refused = || Error::Rpgp(format!("{} does not hold exactly one key", path.display()));
    // A second armored block would not be read at all.
    if armored.matches("-----BEGIN PGP").count() != 1 {
        return Err(refused());
    }
    let (mut keys, _) = SignedSecretKey::from_armor_many(armored.as_bytes())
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

/// Whether `written` is `key` again, locked all over with `passphrase`.
fn is_locked_copy(written: &SignedSecretKey, key: &SignedSecretKey, passphrase: &str) -> bool {
    written.primary_key.fingerprint() == key.primary_key.fingerprint()
        && written.secret_subkeys.len() == key.secret_subkeys.len()
        && written
            .secret_subkeys
            .iter()
            .zip(&key.secret_subkeys)
            .all(|(new, old)| new.key.fingerprint() == old.key.fingerprint())
        && !has_plain_part(written)
        && opens(written, &Password::from(passphrase))
}

/// Lock the secret key in `path` with `passphrase`. The new file is written
/// beside the old one, read back and opened before it takes its place, so
/// `path` holds a key that works whatever fails.
///
/// # Errors
///
/// When the passphrase is empty or does not open a part that is locked already,
/// the file does not hold exactly one key, or the new file can't be written and
/// read back. The old file is then as it was.
pub fn protect(path: &Path, passphrase: &str) -> Result<()> {
    if passphrase.is_empty() {
        return Err(Error::PassphraseEmpty);
    }
    // Replacing a symlink would leave the key it points to in plain text.
    let path = std::fs::canonicalize(path)?;
    let key = sole_secret_key(&path)?;
    let mut locked = key.clone();
    lock(&mut locked, passphrase)?;
    let armored = locked
        .to_armored_string(ArmorOptions::default())
        .map_err(|e| Error::Rpgp(e.to_string()))?;
    let file = staged(&path, armored.as_bytes())?;
    if !is_locked_copy(&sole_secret_key(file.path())?, &key, passphrase) {
        return Err(Error::Rpgp(format!(
            "the locked copy of {} does not read back; the key is unchanged",
            path.display()
        )));
    }
    file.persist(&path).map_err(|e| Error::Io(e.error))?;
    Ok(())
}

/// Whether any secret part of `key` needs a passphrase.
pub(crate) fn is_locked(key: &SignedSecretKey) -> bool {
    key.primary_key.secret_params().is_encrypted()
        || key
            .secret_subkeys
            .iter()
            .any(|subkey| subkey.key.secret_params().is_encrypted())
}

/// Whether `passphrase` opens every locked part of `key`.
pub(crate) fn opens(key: &SignedSecretKey, passphrase: &Password) -> bool {
    let primary = &key.primary_key;
    (!primary.secret_params().is_encrypted()
        || matches!(primary.unlock(passphrase, |_, _| Ok(())), Ok(Ok(()))))
        && key.secret_subkeys.iter().all(|subkey| {
            !subkey.key.secret_params().is_encrypted()
                || matches!(subkey.key.unlock(passphrase, |_, _| Ok(())), Ok(Ok(())))
        })
}

/// A file beside `path` that holds `bytes` and that only its owner can read,
/// ready to take `path`'s place. Dropped, it is removed.
///
/// On Unix its mode is 0600. Windows has no mode bits: the file gets the
/// access list of its directory, which inside a user profile admits that user,
/// the system and administrators.
pub(crate) fn staged(path: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::Builder::new()
        .prefix(".inbx-")
        .suffix(".tmp")
        .tempfile_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
}

/// The passphrase the OS keyring holds for the key, if it holds one.
pub(crate) fn kept_passphrase(fingerprint: &str) -> Result<Option<String>> {
    match keyring::Entry::new(KEYRING_SERVICE, fingerprint)?.get_password() {
        Ok(passphrase) => Ok(Some(passphrase)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(Error::Keyring(e)),
    }
}

/// Keep `key`'s passphrase in the OS keyring, where signing and decrypting
/// look for it.
///
/// # Errors
///
/// When there is no keyring, or it can't be written.
pub fn remember_passphrase(key: &KeyId, passphrase: &str) -> Result<()> {
    keyring::Entry::new(KEYRING_SERVICE, &key.0)?.set_password(passphrase)?;
    Ok(())
}
