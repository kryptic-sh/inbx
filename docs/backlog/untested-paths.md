# Paths no test or run has covered

2026-08-12

- **No test can build the TUI's `App`**, since `App::new` opens the user's own
  store. So no test types into the composer: replacing
  `hjkl_vim_tui::handle_key` in `handle_composer_key` with a no-op left every
  test green (checked 2026-10-27; `body_editor_runs_vim_keys` covers the editor
  alone). `App::decrypt_shown_draft` behind Enter, and `open_encrypted_draft`
  and `show_draft` around the functions that are tested, are uncovered too.
- **Nothing drives a terminal or a real keyring:** the passphrase prompts of
  `pgp keygen`, `protect`, `sign` and `decrypt`, and what the OS keyring does.
- **Non-Unix sync events have never run.** The `not(unix)` `emit_folder_updated`
  and the `inbx-ipc` stubs compile in CI on Windows; the sink tests are
  `cfg(unix)`.
- **Test code makes a reference from a dangling pointer.** The `from_key` tests
  in `binds.rs` turn `std::ptr::dangling()` into a `&App`, which is undefined
  behaviour even though nothing reads it. `from_key` needs only what the gates
  read.
- **Some [budgets](../perf-budgets.md) have no current number:** the threader
  benches have not been run since `6dc7d90` changed the threader, and neither
  resident memory with 100k messages indexed nor the binary's start-up time has
  been measured.
