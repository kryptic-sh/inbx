//! What PGP needs from the account: the flags of a composed message, and its
//! encrypted drafts.

use inbx_composer::{
    Composer,
    PgpFlags,
};
use inbx_config::Account;
use inbx_contacts::PubkeyLookup;

use crate::{
    drafts,
    pgp_keys,
};

/// The keys a message is signed and encrypted with.
pub(super) struct PgpKeys {
    pub source: Box<dyn inbx_pgp::KeySource>,
    pub signer: inbx_pgp::KeyId,
    /// The keys of the To and Cc recipients, and the sender's when signing.
    pub recipients: Vec<inbx_pgp::ArmoredKey>,
    /// The keys of the Bcc recipients.
    pub hidden: Vec<inbx_pgp::ArmoredKey>,
    /// What the sender should know about the message once it is sent.
    pub notice: Option<&'static str>,
    /// Set when the signing key is stored without a passphrase.
    pub unprotected: Option<String>,
    /// Set when the signing key was picked among several.
    pub picked: Option<String>,
}

/// The signing side of an account's PGP: its config, where the keys are, and
/// which one signs.
async fn signer_for(
    account: &Account,
) -> Result<
    (
        inbx_pgp::PgpConfig,
        Box<dyn inbx_pgp::KeySource>,
        inbx_pgp::KeyId,
    ),
    String,
> {
    let pgp_cfg = match &account.pgp {
        Some(cfg) => cfg.clone(),
        None => {
            return Err("pgp: account has no pgp config; run `inbx pgp keygen` first".to_string());
        }
    };
    let dirs = inbx_config::pgp_key_dirs(&account.name, &pgp_cfg).map_err(|e| e.to_string())?;
    let source = inbx_pgp::key_source_for(&pgp_cfg, &dirs).map_err(|e| e.to_string())?;

    let signer = if let Some(fpr) = &pgp_cfg.key_fingerprint {
        inbx_pgp::KeyId(fpr.clone())
    } else {
        match source.list_keys().await {
            Ok(keys) => {
                let k = keys
                    .into_iter()
                    .next()
                    .ok_or("pgp: no keys found in managed dir")?
                    .0;
                tracing::info!(
                    "pgp: no key_fingerprint configured; using first key {}",
                    k.0
                );
                k
            }
            Err(e) => return Err(format!("pgp: list keys failed: {e}")),
        }
    };
    Ok((pgp_cfg, source, signer))
}

/// What to tell the user when the signing key has no passphrase.
fn unprotected_warning(
    account: &Account,
    pgp_cfg: &inbx_pgp::PgpConfig,
    signer: &inbx_pgp::KeyId,
) -> Result<Option<String>, String> {
    if pgp_cfg.key_source != inbx_pgp::KeySourceKind::InbxManaged {
        return Ok(None);
    }
    let source = pgp_keys::managed_source(&account.name, pgp_cfg).map_err(|e| e.to_string())?;
    Ok(pgp_keys::unprotected_notice(&source, signer, &account.name))
}

/// The bytes `composer` is stored as in Drafts. With encryption on, that is
/// encrypted to the account's own key, or refused: never plain text.
pub(super) async fn draft_mime(account: &Account, composer: &Composer) -> Result<Vec<u8>, String> {
    if !composer.pgp.encrypt {
        return composer.to_mime().map_err(|e| e.to_string());
    }
    encrypted_draft(account, composer)
        .await
        .map_err(|why| format!("draft not saved, as it can't be encrypted: {why}"))
}

async fn encrypted_draft(account: &Account, composer: &Composer) -> Result<Vec<u8>, String> {
    let (pgp_cfg, source, signer) = signer_for(account).await?;
    // gpg lists public keys, so the first one may be someone else's.
    if pgp_cfg.key_source == inbx_pgp::KeySourceKind::Gnupg && pgp_cfg.key_fingerprint.is_none() {
        return Err("pgp: set pgp.key_fingerprint".to_string());
    }
    let own = source
        .export_public(&signer)
        .await
        .map_err(|e| format!("pgp: export own key: {e}"))?;
    // A draft that can't be opened again is lost, so open a probe first.
    let probe = source
        .encrypt_to(std::slice::from_ref(&own), &[], b"probe")
        .await
        .map_err(|e| e.to_string())?;
    source
        .decrypt(&probe)
        .await
        .map_err(|e| format!("pgp: your key can't open it: {e}"))?;
    composer
        .to_encrypted_draft(&*source, &own)
        .await
        .map_err(|e| e.to_string())
}

/// The preview of an encrypted draft: what it says, or why it can't be read.
pub(super) async fn draft_preview(account: &Account, raw: &[u8]) -> Result<String, String> {
    let opened = async {
        let (pgp_cfg, source, signer) = signer_for(account).await?;
        let text = drafts::draft_text(&*source, raw).await?;
        let warning = unprotected_warning(account, &pgp_cfg, &signer)?;
        Ok::<_, String>((text, warning))
    };
    match opened.await {
        Ok((text, None)) => Ok(format!("[PGP encrypted draft]\n\n{text}")),
        Ok((text, Some(warning))) => Ok(format!("[PGP encrypted draft]\n[{warning}]\n\n{text}")),
        Err(why) => Err(format!("[PGP encrypted draft, can't be read: {why}]")),
    }
}

/// The keys `composer`'s sign and encrypt flags need, or why they can't be had.
///
/// Each recipient's key is the `*.pub.asc` for their address in the key
/// directory, or the one in `contacts`, which hands out confirmed keys only.
/// The account's own address is served by its signing key.
pub(super) async fn keys_for(
    account: &Account,
    composer: &Composer,
    contacts: Option<&dyn PubkeyLookup>,
) -> Result<PgpKeys, String> {
    let (pgp_cfg, source, signer) = signer_for(account).await?;

    let mut recipients = Vec::new();
    let mut hidden = Vec::new();
    let mut notice = None;
    if composer.pgp.encrypt {
        let dirs = inbx_config::pgp_key_dirs(&account.name, &pgp_cfg).map_err(|e| e.to_string())?;
        let keys = inbx_pgp::RecipientKeys {
            dirs,
            fallback: contacts,
        };
        let (visible, blind) = composer.recipients();
        let is_own = |address: &str| address.eq_ignore_ascii_case(&account.email);
        // Only a signing key, or a configured one, is known to be the
        // account's own.
        let to_self = visible.iter().chain(&blind).any(|a| is_own(a));
        let mut own = None;
        if composer.pgp.sign || (to_self && pgp_cfg.key_fingerprint.is_some()) {
            let key = source
                .export_public(&signer)
                .await
                .map_err(|e| format!("pgp: export own key: {e}"))?;
            // A signing key need not be able to receive anything.
            let test = source
                .encrypt_to(std::slice::from_ref(&key), &[], b"test")
                .await;
            own = test.is_ok().then_some(key);
        }
        let mut missing = Vec::new();
        for (addresses, found) in [(visible, &mut recipients), (blind, &mut hidden)] {
            for address in addresses {
                if let Some(own) = own.as_ref().filter(|_| is_own(&address)) {
                    found.push(own.clone());
                    continue;
                }
                match keys.lookup(&address).await {
                    Ok(Some(key)) => found.push(key),
                    Ok(None) => missing.push(address),
                    Err(e) => return Err(format!("pgp encrypt: {e}")),
                }
            }
        }
        if !missing.is_empty() {
            return Err(format!(
                "pgp encrypt: no key for {}; put their *.pub.asc in {} or confirm one \
                 with `inbx contacts key`",
                missing.join(", "),
                keys.dirs.own.display()
            ));
        }
        // So the sender can read what they sent.
        if composer.pgp.sign {
            match own {
                Some(own) => {
                    if !recipients.iter().chain(&hidden).any(|k| k.0 == own.0) {
                        recipients.push(own);
                    }
                }
                None => {
                    notice = Some(
                        "your key has no usable encryption subkey, so you can't read the sent copy",
                    );
                }
            }
        }
    }

    let unprotected = if composer.pgp.sign {
        unprotected_warning(account, &pgp_cfg, &signer)?
    } else {
        None
    };

    // Without a fingerprint the signer is a pick among the keys, so name it.
    let several = composer.pgp.sign
        && pgp_cfg.key_fingerprint.is_none()
        && pgp_cfg.key_source == inbx_pgp::KeySourceKind::InbxManaged
        && source.list_keys().await.map_err(|e| e.to_string())?.len() > 1;
    let picked = several.then(|| {
        format!(
            "signed with PGP key {}; set pgp.key_fingerprint to choose the key",
            signer.0
        )
    });

    Ok(PgpKeys {
        source,
        signer,
        recipients,
        hidden,
        notice,
        unprotected,
        picked,
    })
}

/// Turn the PGP flags off when the account can't use PGP at all, so that a
/// message which switches them on can't stop replies. Returns why.
///
/// A recipient without a key leaves them on: the send refuses and says so,
/// where turning them off here would send the reply in plain text.
pub(super) async fn disable_unusable(account: &Account, composer: &mut Composer) -> Option<String> {
    if !composer.pgp.sign && !composer.pgp.encrypt {
        return None;
    }
    // gpg lists public keys, so without a fingerprint the first one may not be
    // the account's own.
    let unnamed_signer = account.pgp.as_ref().is_some_and(|pgp| {
        pgp.key_source == inbx_pgp::KeySourceKind::Gnupg && pgp.key_fingerprint.is_none()
    });
    let reason = if unnamed_signer {
        "pgp: set pgp.key_fingerprint".to_string()
    } else {
        signer_for(account).await.err()?
    };
    composer.pgp = PgpFlags::default();
    Some(reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(pgp: Option<inbx_pgp::PgpConfig>) -> Account {
        Account {
            name: "test".into(),
            email: "me@example.com".into(),
            imap_host: "imap.example.com".into(),
            imap_port: 993,
            imap_security: Default::default(),
            smtp_host: "smtp.example.com".into(),
            smtp_port: 465,
            smtp_security: Default::default(),
            username: "me@example.com".into(),
            auth: Default::default(),
            transport: Default::default(),
            pgp,
            proxy: None,
            carddav: None,
        }
    }

    fn encrypting(account: &Account) -> Composer {
        let mut composer = Composer::new_blank(inbx_composer::Identity::from_account(account));
        composer.set_to("bob@example.com");
        composer.pgp = PgpFlags {
            sign: true,
            encrypt: true,
        };
        composer
    }

    #[tokio::test]
    async fn pgp_is_turned_off_for_an_account_without_it() {
        let account = account(None);
        let mut composer = encrypting(&account);
        assert!(disable_unusable(&account, &mut composer).await.is_some());
        assert_eq!(composer.pgp, PgpFlags::default());
    }

    #[tokio::test]
    async fn pgp_is_turned_off_without_a_signing_key() {
        let empty = tempfile::tempdir().unwrap();
        let account = account(Some(inbx_pgp::PgpConfig {
            key_source: inbx_pgp::KeySourceKind::InbxManaged,
            managed_dir: Some(empty.path().to_path_buf()),
            ..Default::default()
        }));
        let mut composer = encrypting(&account);
        assert!(disable_unusable(&account, &mut composer).await.is_some());
        assert_eq!(composer.pgp, PgpFlags::default());
    }

    #[tokio::test]
    async fn pgp_stays_on_when_only_a_recipient_key_is_missing() {
        let empty = tempfile::tempdir().unwrap();
        let account = account(Some(inbx_pgp::PgpConfig {
            key_source: inbx_pgp::KeySourceKind::InbxManaged,
            key_fingerprint: Some("0123456789abcdef".into()),
            managed_dir: Some(empty.path().to_path_buf()),
            ..Default::default()
        }));
        let mut composer = encrypting(&account);
        assert_eq!(disable_unusable(&account, &mut composer).await, None);
        assert!(composer.pgp.encrypt && composer.pgp.sign);
    }

    /// Write a new key for `email` into `dir`; returns its id and public half.
    async fn key_for(dir: &std::path::Path, email: &str) -> (String, String) {
        use inbx_pgp::KeySource;

        let (key_id, _) = inbx_pgp::inbx_managed::keygen(dir, "Test", email, None)
            .await
            .unwrap();
        let public = inbx_pgp::inbx_managed::InbxManagedSource::new(dir.to_path_buf())
            .export_public(&key_id)
            .await
            .unwrap();
        (key_id.0, public.0)
    }

    /// An account whose key directory holds its own key, and that key.
    async fn account_with_key(dir: &std::path::Path) -> (Account, String) {
        let (fingerprint, public) = key_for(dir, "me@example.com").await;
        let account = account(Some(inbx_pgp::PgpConfig {
            key_source: inbx_pgp::KeySourceKind::InbxManaged,
            key_fingerprint: Some(fingerprint),
            managed_dir: Some(dir.to_path_buf()),
            ..Default::default()
        }));
        (account, public)
    }

    /// Copy a new key's public half into `dir`, as someone else's would be.
    async fn add_public_key(dir: &std::path::Path, email: &str) -> String {
        let elsewhere = tempfile::tempdir().unwrap();
        let (fingerprint, public) = key_for(elsewhere.path(), email).await;
        std::fs::write(dir.join(format!("{fingerprint}.pub.asc")), &public).unwrap();
        public
    }

    fn armored(keys: &[inbx_pgp::ArmoredKey]) -> Vec<&str> {
        keys.iter().map(|key| key.0.as_str()).collect()
    }

    #[tokio::test]
    async fn signing_with_a_plain_key_names_the_command_that_protects_it() {
        let dir = tempfile::tempdir().unwrap();
        let (account, _) = account_with_key(dir.path()).await;
        add_public_key(dir.path(), "bob@example.com").await;

        let keys = keys_for(&account, &encrypting(&account), None)
            .await
            .unwrap();
        let warning = keys.unprotected.expect("a warning");
        assert!(
            warning.contains("inbx pgp protect --account test"),
            "{warning}"
        );
    }

    /// A draft with something in it, encryption on.
    fn secret_draft(account: &Account) -> Composer {
        let mut composer = encrypting(account);
        composer.body.set_content("meet at noon");
        composer
    }

    #[tokio::test]
    async fn a_draft_of_an_encrypted_message_is_encrypted_to_the_sender() {
        let dir = tempfile::tempdir().unwrap();
        let (account, _) = account_with_key(dir.path()).await;

        let raw = draft_mime(&account, &secret_draft(&account)).await.unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("meet at noon"));
        assert!(drafts::is_encrypted_draft(&raw, "\\Draft", None));
        let preview = draft_preview(&account, &raw).await.unwrap();
        assert!(preview.contains("meet at noon"), "{preview}");
    }

    #[tokio::test]
    async fn a_draft_that_cannot_be_encrypted_is_not_stored() {
        let empty = tempfile::tempdir().unwrap();
        let without_pgp = account(None);
        let without_keys = account(Some(inbx_pgp::PgpConfig {
            key_source: inbx_pgp::KeySourceKind::InbxManaged,
            managed_dir: Some(empty.path().to_path_buf()),
            ..Default::default()
        }));
        // A public key whose secret half is elsewhere could not open the draft.
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let (fingerprint, public) = key_for(elsewhere.path(), "me@example.com").await;
        std::fs::write(dir.path().join(format!("{fingerprint}.pub.asc")), public).unwrap();
        let without_secret = account(Some(inbx_pgp::PgpConfig {
            key_source: inbx_pgp::KeySourceKind::InbxManaged,
            key_fingerprint: Some(fingerprint),
            managed_dir: Some(dir.path().to_path_buf()),
            ..Default::default()
        }));

        for account in [without_pgp, without_keys, without_secret] {
            let why = draft_mime(&account, &secret_draft(&account))
                .await
                .expect_err("stored");
            assert!(why.starts_with("draft not saved"), "{why}");
        }
    }

    #[tokio::test]
    async fn a_draft_with_encryption_off_is_stored_as_it_is() {
        let account = account(None);
        let mut composer = secret_draft(&account);
        composer.pgp = PgpFlags::default();
        let raw = draft_mime(&account, &composer).await.unwrap();
        assert!(String::from_utf8_lossy(&raw).contains("meet at noon"));
    }

    #[tokio::test]
    async fn signing_with_one_of_several_keys_names_it_and_the_setting() {
        let dir = tempfile::tempdir().unwrap();
        let (mut account, _) = account_with_key(dir.path()).await;
        account.pgp.as_mut().unwrap().key_fingerprint = None;
        let mut composer = encrypting(&account);
        composer.pgp.encrypt = false;

        let one = keys_for(&account, &composer, None).await.unwrap();
        assert_eq!(one.picked, None);

        key_for(dir.path(), "old@example.com").await;
        let several = keys_for(&account, &composer, None).await.unwrap();
        let picked = several.picked.expect("a notice");
        assert!(picked.contains(&several.signer.0), "{picked}");
        assert!(picked.contains("pgp.key_fingerprint"), "{picked}");
    }

    #[tokio::test]
    async fn a_recipient_without_a_key_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let (account, _) = account_with_key(dir.path()).await;
        let mut composer = encrypting(&account);
        composer.set_bcc("carol@example.com");
        let why = keys_for(&account, &composer, None).await.err().unwrap();
        assert!(why.contains("bob@example.com"), "{why}");
        assert!(why.contains("carol@example.com"), "{why}");
    }

    #[tokio::test]
    async fn only_the_recipients_keys_are_used() {
        let dir = tempfile::tempdir().unwrap();
        let (account, own) = account_with_key(dir.path()).await;
        let bob = add_public_key(dir.path(), "bob@example.com").await;
        let carol = add_public_key(dir.path(), "carol@example.com").await;
        add_public_key(dir.path(), "eve@example.com").await;
        let mut composer = encrypting(&account);
        composer.set_bcc("carol@example.com");

        let keys = keys_for(&account, &composer, None).await.unwrap();
        assert_eq!(armored(&keys.recipients), [bob.as_str(), own.as_str()]);
        assert_eq!(armored(&keys.hidden), [carol.as_str()]);
    }

    #[tokio::test]
    async fn a_contacts_key_serves_an_address_the_directory_lacks() {
        let dir = tempfile::tempdir().unwrap();
        let (account, own) = account_with_key(dir.path()).await;
        let elsewhere = tempfile::tempdir().unwrap();
        let bob = add_public_key(elsewhere.path(), "bob@example.com").await;
        // Stands in for the contacts store's confirmed keys.
        let contacts = inbx_pgp::RecipientKeys {
            dirs: inbx_pgp::KeyDirs::only(elsewhere.path().to_path_buf()),
            fallback: None,
        };
        let composer = encrypting(&account);

        let keys = keys_for(&account, &composer, Some(&contacts))
            .await
            .unwrap();
        assert_eq!(armored(&keys.recipients), [bob.as_str(), own.as_str()]);
    }

    #[tokio::test]
    async fn your_own_address_is_served_by_your_signing_key() {
        let dir = tempfile::tempdir().unwrap();
        let (account, _) = account_with_key(dir.path()).await;
        let fingerprint = account.pgp.as_ref().unwrap().key_fingerprint.clone();
        std::fs::remove_file(dir.path().join(format!("{}.pub.asc", fingerprint.unwrap()))).unwrap();
        let bob = add_public_key(dir.path(), "bob@example.com").await;
        let mut composer = encrypting(&account);
        composer.set_cc("Me@example.com");

        let keys = keys_for(&account, &composer, None).await.unwrap();
        // Bob's key and the account's own, once.
        assert_eq!(keys.recipients.len(), 2);
        assert_eq!(keys.recipients[0].0, bob);
        assert!(keys.notice.is_none());
    }

    #[tokio::test]
    async fn an_own_key_that_cannot_receive_is_left_out_with_a_notice() {
        let dir = tempfile::tempdir().unwrap();
        let (account, _) = account_with_key(dir.path()).await;
        let fingerprint = account.pgp.as_ref().unwrap().key_fingerprint.clone();
        let own = dir.path().join(format!("{}.pub.asc", fingerprint.unwrap()));
        // Stands in for a key with nothing to encrypt to.
        std::fs::write(own, "no encryption key").unwrap();
        let bob = add_public_key(dir.path(), "bob@example.com").await;

        let keys = keys_for(&account, &encrypting(&account), None)
            .await
            .unwrap();
        assert_eq!(armored(&keys.recipients), [bob.as_str()]);
        assert!(keys.notice.is_some());
    }
}
