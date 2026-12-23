# TUI bugs

2026-05-04

Found by reading the code; not reproduced.

- **A curses `pinentry` may leave a bad screen**, after Enter on a `gnupg`
  draft, a signed send or a draft save. Nothing clears and redraws the terminal
  afterwards.
- **Unselectable folders show after a folder create, rename or delete.**
  `handle_task_result` reloads with `list_folders`, not
  `list_selectable_folders`.
- **OAuth login cannot work as shown.** The status says "opening browser",
  nothing opens one, and `oauth::login` prints the URL over the alternate
  screen.
- **The terminal stays in raw mode** if the splash screen returns an error
  (`tui::run`).
- **A read receipt already answered or declined is asked again after a
  restart.** `receipt_responded` is held in memory, and by UID alone.
