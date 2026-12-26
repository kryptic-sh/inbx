//! Drafts stored encrypted: telling them from other mail, and reading them.

use std::io::IsTerminal as _;

use anyhow::{
    Context,
    Result,
    anyhow,
    bail,
};
use inbx_config::Account;
use inbx_pgp::{
    KeySource,
    KeySourceKind,
};
use inbx_render::{
    RemotePolicy,
    SecureKind,
};

use crate::pgp_keys;

/// Whether `raw` is an encrypted draft, by the message's flags or the special
/// use of its folder. Other encrypted mail is not decrypted on opening.
pub(crate) fn is_encrypted_draft(raw: &[u8], flags: &str, folder_use: Option<&str>) -> bool {
    (flags.contains("\\Draft") || folder_use == Some("\\Drafts"))
        && inbx_render::pgp::detect(raw).kind == SecureKind::PgpEncrypted
}

/// The text of `raw`, a message in `folder` of `account`, when it is an
/// encrypted draft; `None` for any other message.
pub(crate) async fn opened_draft(
    account: &Account,
    folder: &str,
    flags: &str,
    raw: &[u8],
) -> Result<Option<String>> {
    let folder_use = inbx_store::Store::open(&account.name)
        .await?
        .list_folders()
        .await?
        .into_iter()
        .find(|known| known.name == folder)
        .and_then(|known| known.special_use);
    if !is_encrypted_draft(raw, flags, folder_use.as_deref()) {
        return Ok(None);
    }
    let pgp = account
        .pgp
        .as_ref()
        .with_context(|| format!("no pgp config for account {}", account.name))?;
    // A script has no one to type a passphrase, so nothing may ask for one.
    let source = if std::io::stdin().is_terminal() {
        pgp_keys::key_source(&account.name, pgp)?
    } else if pgp.key_source == KeySourceKind::Gnupg {
        bail!("not opened with gpg outside a terminal, as it may ask for a passphrase");
    } else {
        inbx_pgp::key_source_for(pgp, &inbx_config::pgp_key_dirs(&account.name, pgp)?)?
    };
    pgp_keys::warn_unprotected(&account.name, pgp);
    let text = draft_text(&*source, raw)
        .await
        .map_err(|why| anyhow!("can't read the encrypted draft: {why}"))?;
    Ok(Some(text))
}

/// What the encrypted draft `raw` says, or why `source` can't read it.
pub(crate) async fn draft_text(
    source: &dyn KeySource,
    raw: &[u8],
) -> std::result::Result<String, String> {
    let rendered =
        inbx_render::render_message_with_pgp(raw, RemotePolicy::Block, Some(source), None)
            .await
            .map_err(|e| e.to_string())?;
    match rendered.pgp_verify {
        Some(result) if result.decrypted_body.is_some() => Ok(rendered.plain),
        result => Err(result
            .and_then(|result| result.error)
            .unwrap_or_else(|| "it is not encrypted".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inbx_composer::{
        Composer,
        Identity,
    };
    use inbx_pgp::inbx_managed::{
        InbxManagedSource,
        keygen,
    };

    /// An encrypted draft, and the source that reads it.
    async fn encrypted_draft(dir: &std::path::Path) -> (Vec<u8>, InbxManagedSource) {
        let (key, _) = keygen(dir, "Test", "me@example.com", None).await.unwrap();
        let source = InbxManagedSource::new(dir.to_path_buf());
        let own = source.export_public(&key).await.unwrap();
        let mut composer = Composer::new_blank(Identity {
            name: None,
            email: "me@example.com".into(),
            signature: None,
        });
        composer.set_to("bob@example.com");
        composer.body.set_content("meet at noon");
        let raw = composer.to_encrypted_draft(&source, &own).await.unwrap();
        (raw, source)
    }

    #[tokio::test]
    async fn only_an_encrypted_draft_is_decrypted_on_opening() {
        let dir = tempfile::tempdir().unwrap();
        let (raw, _) = encrypted_draft(dir.path()).await;
        assert!(is_encrypted_draft(&raw, "\\Seen \\Draft", None));
        assert!(is_encrypted_draft(&raw, "\\Seen", Some("\\Drafts")));
        assert!(!is_encrypted_draft(&raw, "\\Seen", None));
        let plain = b"Subject: hi\r\n\r\nmeet at noon\r\n";
        assert!(!is_encrypted_draft(plain, "\\Draft", Some("\\Drafts")));
    }

    #[tokio::test]
    async fn an_encrypted_draft_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let (raw, source) = encrypted_draft(dir.path()).await;
        assert!(!String::from_utf8_lossy(&raw).contains("meet at noon"));
        let text = draft_text(&source, &raw).await.unwrap();
        assert!(text.contains("meet at noon"), "{text}");

        let elsewhere = InbxManagedSource::new(dir.path().join("none"));
        assert!(draft_text(&elsewhere, &raw).await.is_err());
    }
}
