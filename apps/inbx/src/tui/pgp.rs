//! What a composed message's PGP flags need from the account.

use inbx_composer::{Composer, PgpFlags};
use inbx_config::Account;

/// The keys a message is signed and encrypted with.
pub(super) struct PgpKeys {
    pub source: Box<dyn inbx_pgp::KeySource>,
    pub signer: inbx_pgp::KeyId,
    pub recipients: Vec<inbx_pgp::ArmoredKey>,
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
    let source = inbx_pgp::key_source_for(&pgp_cfg).map_err(|e| e.to_string())?;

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

/// The keys `composer`'s sign and encrypt flags need, or why they can't be had.
pub(super) async fn keys_for(account: &Account, composer: &Composer) -> Result<PgpKeys, String> {
    let (pgp_cfg, source, signer) = signer_for(account).await?;

    let recipients = if composer.pgp.encrypt {
        let managed_dir = pgp_cfg.managed_dir.clone().unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            std::path::PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("inbx")
                .join("pgp")
        });
        tracing::warn!(
            "pgp encrypt: loading all pubkeys from {}; \
             drop recipient pubkeys into that dir manually for now",
            managed_dir.display()
        );
        let mut keys = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&managed_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = p
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                if name.ends_with(".pub.asc")
                    && let Ok(raw) = std::fs::read_to_string(&p)
                {
                    keys.push(inbx_pgp::ArmoredKey(raw));
                }
            }
        }
        if keys.is_empty() {
            return Err("pgp encrypt: no recipient pubkeys found in managed_dir; \
                        drop *.pub.asc files there"
                .into());
        }
        keys
    } else {
        Vec::new()
    };

    Ok(PgpKeys {
        source,
        signer,
        recipients,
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
}
