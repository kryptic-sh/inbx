//! Saving the composer to the Drafts folder.

use inbx_composer::Composer;
use inbx_config::Account;
use inbx_store::Store;

/// Append the composer's message to Drafts and close it. Whatever fails, it
/// stays open and `status` says why: an error passed up would end the TUI, and
/// the message with it.
pub(super) async fn store_draft(
    account: &Account,
    store: Option<&Store>,
    composer: &mut Option<Composer>,
    status: &mut String,
) {
    let Some(open) = composer.as_ref() else {
        return;
    };
    let saved = append(account, store, open).await;
    match saved {
        Ok(folder) => {
            *composer = None;
            *status = format!("draft saved to {folder}");
        }
        Err(why) => *status = why,
    }
}

/// Append `composer`'s message to Drafts; returns that folder's name.
async fn append(
    account: &Account,
    store: Option<&Store>,
    composer: &Composer,
) -> Result<String, String> {
    let raw = super::pgp::draft_mime(account, composer).await?;
    let failed = |e: inbx_net::ProviderError| format!("draft not saved: {e}");
    // Hot-path: use MailProvider so JMAP accounts use Email/import.
    let mut provider = inbx_net::connect_provider(account, store)
        .await
        .map_err(failed)?;
    let folders = provider.list_folders().await.map_err(failed)?;
    let drafts = inbx_net::find_drafts_folder(&folders).ok_or("no Drafts folder discovered")?;
    // Only the server's answer may have been lost.
    provider
        .append_draft(&drafts, &raw)
        .await
        .map_err(|e| format!("draft may not be saved: {e}"))?;
    Ok(drafts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use inbx_composer::{
        Identity,
        PgpFlags,
    };

    /// An account whose server refuses connections, and a message being
    /// written from it.
    fn unreachable() -> (Account, Option<Composer>) {
        let account = Account {
            name: "test".into(),
            email: "me@example.com".into(),
            imap_host: "127.0.0.1".into(),
            imap_port: 1,
            imap_security: Default::default(),
            smtp_host: "127.0.0.1".into(),
            smtp_port: 1,
            smtp_security: Default::default(),
            username: "me@example.com".into(),
            auth: Default::default(),
            transport: Default::default(),
            pgp: None,
            proxy: None,
            carddav: None,
        };
        let mut composer = Composer::new_blank(Identity::from_account(&account));
        composer.set_to("bob@example.com");
        (account, Some(composer))
    }

    #[tokio::test]
    async fn a_draft_the_server_cannot_be_reached_for_stays_in_the_composer() {
        let (account, mut composer) = unreachable();
        let mut status = String::new();
        store_draft(&account, None, &mut composer, &mut status).await;
        assert!(composer.is_some());
        assert!(status.starts_with("draft not saved: imap:"), "{status}");
    }

    #[tokio::test]
    async fn a_draft_refused_for_want_of_a_key_stays_in_the_composer() {
        let (account, mut composer) = unreachable();
        composer.as_mut().unwrap().pgp = PgpFlags {
            sign: false,
            encrypt: true,
        };
        let mut status = String::new();
        store_draft(&account, None, &mut composer, &mut status).await;
        assert!(composer.is_some());
        assert!(status.contains("can't be encrypted"), "{status}");
    }
}
