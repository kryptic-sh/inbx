# Composer features: signatures, autocomplete, attachments

2026-04-26

The design listed several of these as shipped; the code does not offer them.

- **No signature, display name or alias can be configured.** Every send builds
  its `Identity` with `Identity::from_account`, which leaves name and signature
  empty. The composer writes plain text only, so there is no HTML signature
  either.
- **No address autocomplete** in To, Cc or Bcc (issue #33). The `C` contacts
  overlay composes to one contact.
- **The TUI composer can't attach a file.** `Composer::attach_path` is used only
  by `inbx send --attach`, and `attach_from_clipboard` has no caller.
- **Attachment types come from the file extension** (no content sniffing, such
  as with `infer`), and there is no size cap.
- **No inline images:** every attachment is added as an ordinary one, with no
  `cid:`.
