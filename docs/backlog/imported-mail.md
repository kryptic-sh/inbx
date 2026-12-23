# Imported mail can't be flagged, moved or deleted

2026-12-23

- **No actions on local mail.** This is mail from `inbx import`
  (`LOCAL_UIDVALIDITY`, UIDs from `LOCAL_UID_BASE`), in a server folder or a
  local-only one. `inbx mark`, `mv`, `flag` and `cp` and the TUI's flag, move
  and copy keys refuse it, as they act on the server first. `<Space>R` skips it,
  so it stays counted as unread. `expunge` still drops an imported row flagged
  `\Deleted` (from the mbox `X-Status:` header) from the index through
  `Store::purge_deleted`. Finishing it: apply these actions to the index and
  Maildir alone when the row is local.
- **Migration 0009 marks two rare kinds of synced mail as imported.** It matches
  what `inbx import` wrote: uidvalidity 0, no `provider_id`, a body file, not
  headers-only. So do bodies stored on JMAP or Graph accounts by 0.1.x or older
  (`provider_id` came in 0.2.0) and not refreshed since, and bodies from an IMAP
  server that sends no UIDVALIDITY. Those rows get a new UID, refuse server
  actions and survive sync, which stores the server's copy beside them. The
  index alone cannot tell them from imports.
