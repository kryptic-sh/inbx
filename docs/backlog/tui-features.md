# TUI features not built

2026-04-26

- **No user keymap:** chords live in the `BINDS` table and are not read from the
  config.
- **No mouse support.** The TUI captures the mouse, then drops every event that
  is not a key, so clicks and the wheel do nothing.
- **No Markdown rendering** of message bodies.
- **No attachment preview, and no hand-off to another program.** The picker only
  saves a part. Issue #17 is an in-TUI preview with highlighting; calendar files
  and other parts could go to the desktop's opener (`xdg-open` is used only for
  unsubscribe links).
- **No way to allow remote content for a sender:** `RemotePolicy::Allow` exists
  and no binary picks it.
