# Bugs in composing, unsubscribing, contacts and saving mail

2026-12-23

Found by reading the code at `aba39e0`; not reproduced.

- **`inbx send --attach` loses headers.** `rebuild_with_attachments` keeps only
  subject, recipient addresses and text, so `In-Reply-To`, `References` and
  display names are dropped.
- **Reply-all reads only the last To and Cc header** (`Composer::new_reply`),
  and leaves out an entry it cannot read. The composer shows what it kept.
- **The TUI decodes a `mailto:` unsubscribe link wrongly** (`parse_mailto`): a
  `+` in the subject or body becomes a space, which can break an unsubscribe
  token, and a percent-encoded address is never decoded.
- **`inbx contacts add` likely never pushes to CardDAV.**
  `ContactsStore::upsert` spawns the upload and the command returns at once,
  ending the runtime (read, not tried).
- **Saving an attachment overwrites** a file of the same name in the download
  directory (`save_attachment`).
- **Downloaded bodies are marked read on disk.** `cmd_fetch` and `sync_once`
  pass `\Seen` to `write_maildir` whatever the message's flags.
- **Flags silently ignored:** `inbx graph fetch --limit`, and
  `inbx export --uid` without `--eml`.
