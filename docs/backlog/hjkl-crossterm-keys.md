# How inbx reads keys once hjkl takes ttyr's

2026-11-17

The `hjkl-*` crates stay on 0.43 until this is decided. From 0.46.0 hjkl's TUI
crates take ttyr's `KeyEvent` instead of crossterm's (`ttyr_to_input`, and
`handle_key` in `hjkl_vim_tui` and `hjkl_picker_tui`). inbx reads every terminal
event through crossterm's `EventStream` (`tui/mod.rs`, `tui/splash.rs`), so with
only the bump `apps/inbx/src/tui/keys.rs` fails to build: the header-field and
wizard `crossterm_to_input` calls, the composer body's
`hjkl_vim_tui::handle_key` and the `hjkl_picker_tui::handle_key` arms of
`handle_active_picker_key` (checked 2026-11-17). hjkl re-exports only
`ttyr::event::KeyEvent`, not `KeyCode` or `KeyModifiers`, and that type is
`#[non_exhaustive]`, so the re-export alone cannot turn a crossterm key into a
ttyr one.

The options:

- **Add `ttyr` 0.3 as a direct dependency of `apps/inbx`.** Either convert at
  the boundary (a crossterm-to-ttyr function in `keys.rs` feeding the hjkl entry
  points), or move the TUI's input and drawing to ttyr as hjkl and tmxr (commit
  00294bf) did, dropping `crossterm` and enabling ratatui's backend some other
  way. The second replaces `EventStream`, raw mode and mouse capture, and
  `binds.rs`'s key types.
- **No new dependency: skip hjkl's `-tui` key adapters.** Convert crossterm keys
  to `hjkl_engine::Input` in inbx (about twenty lines, 0.43's
  `crossterm_to_input`), call `hjkl_vim::dispatch_input` and
  `Editor::emit_cursor_shape_if_changed` for the body, and route picker keys to
  `Picker::cancel`, `accept`, `select_next`, `select_prev`, `handle_source_key`
  and `handle_query_input` as `hjkl_picker_tui::handle_key` does. `apps/inbx`
  then lists `hjkl-vim` and `hjkl-engine` (already workspace dependencies) and
  may drop `hjkl-vim-tui`, `hjkl-picker-tui` and `hjkl-engine-tui`. The cost is
  a copy of hjkl's picker key routing that can drift.

Either way every `hjkl-*` entry moves in one change
(`cargo upgrade --incompatible -p hjkl-<crate>@<version>` for each), since a
single bump leaves two hjkl versions in the graph. Dependabot's per-crate pull
requests (#91 to #95, #100, #101) can't go green alone; close them then.

Recommendation (not an answer): add `ttyr` and convert at the boundary, the
smaller change that copies none of hjkl's key routing.
