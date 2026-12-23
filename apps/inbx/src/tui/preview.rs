//! Decrypting the encrypted draft shown in the preview pane.

use std::collections::HashMap;

use super::app::App;
use super::tasks::TaskResult;
use crate::drafts;

/// The folder and uid of a draft.
type DraftId = (String, i64);

/// The encrypted drafts that were opened, or are being opened.
pub(super) type OpenedDrafts = HashMap<DraftId, Draft>;

pub(super) struct Draft {
    /// The message it came from: a folder can give out a uid again.
    raw: Vec<u8>,
    /// What to show, or why it can't be read. `None` while it is decrypted.
    text: Option<Result<String, String>>,
}

const DECRYPTING: &str = "[PGP encrypted draft: decrypting…]";
const PRESS_ENTER: &str = "[PGP encrypted draft: press Enter in the message list to decrypt it]";

/// What the preview shows for draft `id` when it comes up, and whether to
/// decrypt it in the background. Never with `gpg`, which may ask for a
/// passphrase on this terminal while the TUI reads its keys.
fn on_show(drafts: &mut OpenedDrafts, id: DraftId, raw: &[u8], gpg: bool) -> (String, bool) {
    if let Some(draft) = drafts.get(&id).filter(|draft| draft.raw == raw) {
        let body = match &draft.text {
            Some(Ok(text) | Err(text)) => text.as_str(),
            None => DECRYPTING,
        };
        return (body.to_owned(), false);
    }
    if gpg {
        return (PRESS_ENTER.to_owned(), false);
    }
    let raw = raw.to_vec();
    drafts.insert(id, Draft { raw, text: None });
    (DECRYPTING.to_owned(), true)
}

/// Whether Enter has to decrypt draft `id`: not one that is open, or being
/// opened. One that could not be read is tried again.
fn wants_decrypting(drafts: &OpenedDrafts, id: &DraftId, raw: &[u8]) -> bool {
    drafts
        .get(id)
        .is_none_or(|draft| draft.raw != raw || matches!(draft.text, Some(Err(_))))
}

/// Keep what decrypting draft `id` gave, and return what the preview is to show
/// for it: nothing when it has moved on to what `shown` names.
fn keep(
    drafts: &mut OpenedDrafts,
    id: &DraftId,
    raw: &[u8],
    text: Result<String, String>,
    shown: Option<&DraftId>,
) -> Option<String> {
    let draft = drafts.get_mut(id).filter(|draft| draft.raw == raw)?;
    let body = match &text {
        Ok(text) | Err(text) => text.clone(),
    };
    draft.text = Some(text);
    (shown == Some(id)).then_some(body)
}

impl App {
    fn is_draft(&self, folder: &str, flags: &str, raw: &[u8]) -> bool {
        let folder_use = self
            .folders
            .iter()
            .find(|row| row.name == folder)
            .and_then(|row| row.special_use.as_deref());
        drafts::is_encrypted_draft(raw, flags, folder_use)
    }

    /// Show the message in the preview as a draft, if it is an encrypted one.
    /// When it is decrypted in the background, the preview follows with
    /// [`TaskResult::DraftOpened`].
    pub(super) fn open_encrypted_draft(
        &mut self,
        uid: i64,
        folder: String,
        flags: &str,
        raw: Vec<u8>,
    ) {
        if !self.is_draft(&folder, flags, &raw) {
            return;
        }
        let gpg = self
            .account
            .pgp
            .as_ref()
            .is_some_and(|pgp| pgp.key_source == inbx_pgp::KeySourceKind::Gnupg);
        let id = (folder.clone(), uid);
        let (body, decrypt) = on_show(&mut self.opened_drafts, id, &raw, gpg);
        self.body = body;
        if decrypt {
            let account = self.account.clone();
            let tx = self.task_tx.0.clone();
            tokio::spawn(async move {
                let text = super::pgp::draft_preview(&account, &raw).await;
                let _ = tx.send(TaskResult::DraftOpened {
                    folder,
                    uid,
                    raw,
                    text,
                });
            });
        }
    }

    /// Decrypt the draft in the preview, when Enter asks for it. This runs on
    /// the event loop, as signing does, so no keys are read while `gpg` asks for
    /// a passphrase.
    pub(super) async fn decrypt_shown_draft(&mut self) {
        if self.preview_raw_headers {
            return;
        }
        let Some(message) = self.current_message() else {
            return;
        };
        let Some(path) = message.maildir_path.clone() else {
            return;
        };
        let (folder, uid) = (message.folder.clone(), message.uid);
        let flags = message.flags.clone();
        let Ok(raw) = std::fs::read(path) else {
            return;
        };
        let id = (folder.clone(), uid);
        if !self.is_draft(&folder, &flags, &raw)
            || !wants_decrypting(&self.opened_drafts, &id, &raw)
        {
            return;
        }
        let text = super::pgp::draft_preview(&self.account, &raw).await;
        self.opened_drafts.insert(
            id,
            Draft {
                raw: raw.clone(),
                text: None,
            },
        );
        self.show_draft(&folder, uid, &raw, text);
    }

    /// Show a decrypted draft, unless the preview has moved on.
    pub(super) fn show_draft(
        &mut self,
        folder: &str,
        uid: i64,
        raw: &[u8],
        text: Result<String, String>,
    ) {
        let shown = self
            .current_message()
            .filter(|_| !self.preview_raw_headers)
            .map(|message| (message.folder.clone(), message.uid));
        let id = (folder.to_owned(), uid);
        if let Some(body) = keep(&mut self.opened_drafts, &id, raw, text, shown.as_ref()) {
            self.body = body;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(uid: i64) -> DraftId {
        ("Drafts".to_owned(), uid)
    }

    #[test]
    fn gpg_is_not_asked_until_enter() {
        let mut drafts = OpenedDrafts::new();
        let shown = on_show(&mut drafts, id(1), b"one", true);
        assert_eq!(shown, (PRESS_ENTER.to_owned(), false));
        assert!(wants_decrypting(&drafts, &id(1), b"one"));
    }

    #[test]
    fn a_draft_is_decrypted_once_however_often_it_comes_up() {
        let mut drafts = OpenedDrafts::new();
        assert!(on_show(&mut drafts, id(1), b"one", false).1);
        let again = on_show(&mut drafts, id(1), b"one", false);
        assert_eq!(again, (DECRYPTING.to_owned(), false));
        assert!(!wants_decrypting(&drafts, &id(1), b"one"));

        keep(&mut drafts, &id(1), b"one", Ok("text".into()), Some(&id(1)));
        for gpg in [false, true] {
            let kept = on_show(&mut drafts, id(1), b"one", gpg);
            assert_eq!(kept, ("text".to_owned(), false));
        }
        assert!(!wants_decrypting(&drafts, &id(1), b"one"));
        // Another message under the same uid is another draft.
        assert!(on_show(&mut drafts, id(1), b"two", false).1);
    }

    #[test]
    fn a_draft_that_could_not_be_read_is_tried_again_on_enter() {
        let mut drafts = OpenedDrafts::new();
        on_show(&mut drafts, id(1), b"one", false);
        keep(&mut drafts, &id(1), b"one", Err("locked".into()), None);
        let kept = on_show(&mut drafts, id(1), b"one", false);
        assert_eq!(kept, ("locked".to_owned(), false));
        assert!(wants_decrypting(&drafts, &id(1), b"one"));
    }

    #[test]
    fn a_result_for_a_draft_no_longer_shown_leaves_the_preview_alone() {
        let mut drafts = OpenedDrafts::new();
        on_show(&mut drafts, id(1), b"one", false);
        let stale = keep(&mut drafts, &id(1), b"one", Ok("text".into()), Some(&id(2)));
        assert_eq!(stale, None);
        assert_eq!(on_show(&mut drafts, id(1), b"one", false).0, "text");

        // Nor is one taken for a draft forgotten since, as on an account switch.
        let mut forgotten = OpenedDrafts::new();
        let late = keep(
            &mut forgotten,
            &id(1),
            b"one",
            Ok("text".into()),
            Some(&id(1)),
        );
        assert_eq!(late, None);
        assert!(forgotten.is_empty());
    }
}
