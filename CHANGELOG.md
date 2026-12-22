# Changelog

All notable changes to this project will be documented in this file. The format
is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). This
project adheres to [Semantic Versioning](https://semver.org/) once it reaches
0.1.0; the 0.0.x series is a churn phase where breaking changes may land on
patch bumps.

## [Unreleased]

### Added

- `inbx` and `inbx-sync` take `--completions <SHELL>` (bash, zsh, fish,
  powershell, elvish), `--man` and `--man-dir <DIR>`, which writes `inbx.1` and
  a page per subcommand (`inbx-accounts-add.1` and the rest), or `inbx-sync.1`,
  into an existing directory. `inbx sync` has no page of its own: it runs the
  same daemon as `inbx-sync`, whose page is `inbx-sync.1`.
- The AUR (`inbx-bin`), Alpine and Homebrew packages install bash, zsh and fish
  completions and the man pages of both binaries. `inbx completion <SHELL>`
  still works but is no longer listed; use `--completions`.
- TUI: `<Space>R` marks the current folder read — adds `\Seen` on the server for
  every unread message in the loaded list (the most recent 200), then updates
  the local flags in one `mutate_flags` call. Runs as a background task so the
  status-line spinner animates. Closes #34.
- TUI: per-folder unread badge in the sidebar. Folders with unread mail render
  as `Name  (N)` in the unread accent colour. Closes #32.
- TUI: relative timestamp on each message row (`12s`, `3m`, `2h`, `4d`), right
  aligned, with the sender truncated to make room. Closes #27.
- TUI: status line shows the selected folder's last successful sync as
  `synced … ago` (or `never synced`), from a per-folder timestamp the store
  writes only when a complete snapshot applies. The age redraws while idle.
  Closes #35.
- Sync: after a complete provider folder discovery, stored folders absent from
  the listing are removed together with their messages and FTS rows in one
  transaction. Partial or failed discovery never prunes.
- IPC: the server sends an immediate `Hello` after each client subscribes,
  closing the startup race between the TUI's initial load and its event
  subscription. In-process sync fallback now starts on every platform and also
  after a daemon disconnect, guarded so only one fallback runs.

### Changed

- Packages: the AUR (`inbx-bin`), Alpine and Homebrew packages take their
  description, licence and homepage from the `inbx` crate's `Cargo.toml`, and
  the AUR and Alpine packages their maintainer too (only the AUR's changes,
  below). The description is now "Vim-modal, local-first email client for the
  terminal" everywhere (with " (binary release)" on the AUR), replacing "inbx —
  modal-vim email client" on the AUR and Alpine and "Encrypted local-first email
  client for the terminal" on Homebrew, and the homepage is
  `https://www.kryptic.sh/projects/inbx/` instead of `https://inbx.kryptic.sh/`.
  The AUR package's maintainer changes from
  `kryptic.sh <hello at kryptic dot sh>` to `mxaddict <mxaddict@kryptic.sh>`,
  and the AUR repository's `LICENSE` is now the 0BSD licence Arch's RFC 40 puts
  AUR package sources under, in place of a copy of inbx's MIT licence (the
  package still installs inbx's own `LICENSE`). `inbx --help` and
  `inbx-sync --help` show their crate's description.
- Homebrew: the formula installs `inbx-sync` beside `inbx`, as the AUR and
  Alpine packages already do.
- Release: the AUR (`inbx-bin`) and Homebrew jobs render and push their package
  files through the shared `aur-bin` and `brew-tap` actions of
  `kryptic-sh/actions`, and every shared action is pinned to `v0.9.0`. The
  `pkg/aur/PKGBUILD-bin.in` and `pkg/homebrew/inbx.rb.in` templates are gone:
  the actions generate the files, and check them against the release (checksums,
  asset names, `brew style`) before pushing. Prerelease tags skip both jobs.
  `rehearse-release` dry-runs both on `main` once the current version's release
  exists.
- Updated the `hjkl-*` crates to 0.43.4 together (`hjkl-engine`, `hjkl-editor`,
  `hjkl-form` and `hjkl-picker` from 0.3, `hjkl-bonsai` from 0.5,
  `hjkl-clipboard` from 0.5, `hjkl-config` and `hjkl-splash` from 0.2) and
  `ratatui` to 0.30, which brings hjkl's vim-compatibility fixes to the composer
  body and the form fields. `hjkl-ratatui` is replaced by its successor
  `hjkl-editor-tui`; keys reach the composer through `hjkl-vim-tui` and the
  pickers through `hjkl-picker-tui`, and `hjkl-engine-tui`'s
  `crossterm_to_input` replaces the TUI's own copy of that conversion.
- Logging: default `EnvFilter` is now
  `info,html5ever=error,markup5ever=error,ammonia=warn,html2text=warn`.
  `html5ever` / `markup5ever` logged a WARN per element on every ammonia
  sanitise pass and drowned the log file. `RUST_LOG` still overrides. Closes
  #36.
- Pinned `mlugg/setup-zig` to zig 0.15.1 to skip `build.zig.zon` lookup and fix
  post-step CI noise.
- The GitHub release notes are the changelog's section for the tag, replacing
  GitHub's generated notes, and a tag whose version does not match `Cargo.toml`
  or whose changelog section is missing now fails before anything is published.
  The release jobs wait for every check job (`linux`, `windows` and `macos`),
  not only the tests, and the AUR, Homebrew and Alpine jobs run only after the
  release notes succeed. A `workflow_dispatch` from a branch builds but uploads
  and publishes nothing.

### Removed

- Intel macOS (`x86_64-apple-darwin`): releases no longer ship its archive and
  checksum, and the Homebrew formula is for Apple Silicon alone
  (`depends_on arch: :arm64`), so Intel Macs can no longer install it through
  the tap. macOS is Apple Silicon only from the next release.

### Fixed

- The Alpine `.apk` release package no longer depends on an unpinned
  `alpine:latest`, whose abuild 3.18 moved its signing keys and packages. It is
  now built by the shared `alpine-apk` action in a pinned Alpine image and
  installs the same files (`/usr/bin/inbx`, `/usr/bin/inbx-sync`, the licence
  and the README). A prerelease tag (`v1.2.3-rc1`) does not build an `.apk`, as
  an Alpine package version cannot hold a hyphen.
- **The Homebrew formula loads on Homebrew 7.** Homebrew now loads every formula
  in a tap for each OS and architecture when it taps it, and this one only had
  its URLs under `on_macos`, so `brew tap kryptic-sh/tap` failed with "invalid
  syntax in tap" and no kryptic-sh tool could be installed. The URLs moved out
  of `on_macos` and `depends_on :macos` keeps the formula macOS-only.
- Sync: a configured `INBOX` and a discovered `Inbox` no longer sync twice —
  discovery targets are matched case-insensitively to the provider's canonical
  folder name.
- Sync: IMAP, JMAP, and Graph accounts now use their configured provider for
  folder snapshots. Complete snapshots are validated and applied atomically with
  database-issued generations, preventing partial, stale, unreserved, or
  replayed results from pruning newer local state.
- JMAP and Graph: preserve full opaque message identities, validate complete
  pagination and provider-level errors, batch JMAP requests to advertised server
  limits, reject continuation loops, require Graph delta checkpoints, process
  tombstones in final-occurrence order, and persist delta state only after all
  message processing succeeds.
- JMAP: download exact RFC 5322 bodies through the session `downloadUrl`,
  surface per-object mutation failures, preserve mailbox hierarchy with lossless
  path escaping, and expunge every deleted-message batch.
- IMAP: store canonical flag tokens and purge both canonical and legacy deleted
  tokens locally after successful server expunge.
- Storage: snapshot reconciliation preserves ambiguous legacy rows, avoids false
  new-mail notifications for rows it safely rekeys, removes stale FTS entries on
  message deletion, and batches thread ingestion below SQLite's bind limit.
- Network hardening: propagate IMAP stream item errors, bound JMAP EventSource
  records and ManageSieve responses, and require valid bounded ManageSieve
  post-literal delimiters.
- IMAP: updated `async-imap` from 0.10 to 0.12 (with `imap-proto` 0.17), so
  login no longer fails on a server greeting or `LOGIN` reply that contains
  non-ASCII text such as an en dash, or when an unrelated tagged `NO` response
  arrives during `LOGIN`.
- Sync: index downloaded bodies before recording their Maildir paths so failed
  indexing cannot leave rows marked as completely fetched.
- Docs: `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `PLAN.md`, and
  `docs/threat-model.md` corrected against the tree — the workspace listings
  named a nonexistent `inbx-core` crate and omitted `inbx-pgp`, `inbx-dav`,
  `inbx-ipc`, and `inbx-sync`, and several security claims (sequoia-openpgp,
  MIME sniffing, `xdg-open` for attachments, a webview HTML sandbox, cron
  `cargo deny`, insta/proptest/fuzz suites, crates.io publishing) described
  behaviour the code does not have.

### Security

- Updated dependencies to clear cargo-deny advisories: `lettre` 0.11.23 to
  0.11.26 (RUSTSEC-2026-0560 to 0565 and 0665 to 0669), `url` 2.5.8 to 2.5.9
  (RUSTSEC-2026-0592) and `serde_json` 1.0.154 to 1.0.157 (RUSTSEC-2026-0649,
  0650 and 0659). `notify-rust` 4.18.2 to 4.19.0 moves to `zbus` 6, so the
  RUSTSEC-2026-0370 to 0372 ignores are gone from `deny.toml`.
- Bumped `ammonia` to 4.2.5 (RUSTSEC-2026-0533) — the HTML sanitizer used by
  `inbx-render` no longer lets mutation XSS through by combining embedded SVG
  and MathML.
- Bumped `mail-builder` from 0.4 to 2.0, which drops ASCII control characters
  from an address when it writes it, so a CR LF in an address can no longer
  inject header fields into an outgoing message, and keeps bare CR or LF in
  display names, subjects and parameter values out of the output.
- Bumped `rustls-webpki` 0.103.15 → 0.103.16 for RUSTSEC-2026-0382 and
  `webpki-roots` 1.0.7 → 1.0.11 for RUSTSEC-2026-0381, which stop trusting
  certificate paths through distrusted emSign intermediates and drop the emSign
  ECC Root CA - G3 (the root store under `reqwest`'s TLS), and `tokio` 1.52.1 →
  1.54.1 for RUSTSEC-2026-0386 (`AsyncFd::new` and related constructors could
  violate I/O safety).
- Bumped `ammonia` to 4.2.4 (RUSTSEC-2021-0157, RUSTSEC-2021-0158,
  RUSTSEC-2026-0373) — the HTML sanitizer used by `inbx-render` now escapes
  `url("")` in CSS style attributes, matches the CSS `url` function
  case-insensitively, and strips the SVG `animateMotion`, `animateTransform` and
  `animateColor` tags it let through.
- Bumped `rustls` to 0.23.46 (RUSTSEC-2026-0285, RUSTSEC-2026-0346,
  RUSTSEC-2026-0348, RUSTSEC-2026-0349) — the TLS stack under IMAP/SMTP
  (`inbx-net`, `lettre`) and the HTTPS clients no longer accepts TLS 1.3
  handshake messages across encryption levels, prints TLS secrets in `Debug`
  output, allocates up to 1 GiB decompressing a certificate before
  authentication, or lets a ServerHello downgrade later connections to classical
  key exchange.
- Bumped `ammonia` to 4.1.4 (RUSTSEC-2026-0213) — the HTML sanitizer used by
  `inbx-render` no longer passes through XSS via SVG `animate` / `set` animation
  tags.
- Bumped `crossbeam-epoch` to 0.9.20 (RUSTSEC-2026-0204) — transitive via
  `ignore` → `hjkl-picker`; fixes the invalid pointer dereference in the
  `fmt::Pointer` impl for `Atomic` / `Shared`.

## [0.7.0] - 2026-05-06

### Added

- TUI: friendly folder names — `[Gmail]/Trash` renders as `Trash`,
  `[Gmail]/Sent Mail` as `Sent`, etc., via the IMAP `special_use` attributes
  (`\Trash`, `\Sent`, `\Drafts`, `\Junk`, `\Flagged`, `\All`, `\Archive`).
  `INBOX` shows as `Inbox`. Server-side names unchanged.
- TUI: two-line message rows — sender on top, subject below. Unread bold on both
  lines; selection covers the full block.
- TUI: animated spinner in the body pane while a header-only message is being
  fetched (replaces the static `[fetching body…]` placeholder).

### Changed

- TUI: tracing output writes to the daily log file only when running in TUI mode
  (`inbx` no-arg or `inbx tui`). The stderr layer corrupted the alt-screen on
  errors. CLI subcommands still tee stderr + file.
- TUI: dropped the `> ` highlight symbol from the messages list. The two-line
  rows misaligned because the symbol gutter only shifted the first line;
  REVERSED background now covers the full item cleanly.

### Fixed

- TUI: hide `\Noselect` virtual parent folders (e.g. Gmail's `[Gmail]`) from the
  folders pane. They can't be selected anyway.

## [0.6.0] - 2026-05-06

### Changed

- TUI: OAuth login, IMAP expunge, List-Unsubscribe mailto send, and read-receipt
  SMTP send now use the `spawn_pending` / `TaskResult` pattern so the busy
  spinner animates in the status line during the network round-trip instead of
  freezing the event loop. New `TaskResult` variants: `OAuthLoginDone`,
  `ComposerSent`, `ExpungeDone`, `UnsubscribeDone`, `ReadReceiptDone`.
- TUI: `ComposerSend` (`<Enter>` in composer) — MIME building (including PGP key
  lookup from local disk) runs in the calling context; only the SMTP submit is
  offloaded to a background task so the spinner shows during the network wait.
  On SMTP failure the message is queued in the outbox as before.
- TUI: bumped `hjkl-splash` to 0.2 — internal clock, no manual `advance()` call.
  Period explicit at 33 ms via `with_period` to preserve the prior speed.
- TUI: auto-fetches body when previewing a header-only message — no Enter
  required. Placeholder `[fetching body…]` shows until the body lands.
- Build: `inbx-sync` is now part of `default-members` so bare `cargo build`
  compiles both binaries.

### Added

- TUI: splash screen animation on startup via `hjkl-splash`; plays a cursor
  trace over the inbx figlet art and fades to the inbox (closes #25).
- TUI: `H` toggles raw RFC 5322 header view in the preview pane (closes #24).
- TUI: `y` opens a copy-to-folder picker (IMAP UID COPY) mirroring the move
  picker (`m`) with a "Copy" mode indicator in the title (closes #23).
- TUI: `<Space>t` opens a template picker; selecting a template opens the
  composer pre-filled via `inbx_composer::templates::from_template` (closes
  #20).
- TUI: `<Space>F` opens a folder CRUD overlay (Create / Rename / Delete) backed
  by `MailProvider::{create,rename,delete}_folder`; ops fire on a background
  tokio task and post `TaskResult::FolderOp` (closes #18).
- `crates/inbx-sync`: new library crate exposing `Config` + `run()`. Sync engine
  internals (outbox drain, IMAP fetch, IDLE loop, autocrypt harvest, FTS
  indexing) extracted from `apps/inbx-sync/src/main.rs` into a reusable lib. No
  behavior change for existing daemon users (closes #26).
- `inbx sync` subcommand: same flags as the `inbx-sync` standalone binary; binds
  IPC server and calls `inbx_sync::run`. Useful for environments where only the
  `inbx` binary is installed (closes #26).
- Multi-folder sync: each account now syncs **all server folders** per cycle
  (auto-discovered via `inbx_net::list_folders`). Push / IDLE watches only the
  `--idle-folder` (default: `INBOX`); a push event or the periodic poll timer
  (300 s default) triggers a full re-sync of every folder. Per-folder errors are
  isolated — a failing folder logs a warning and the cycle continues. Pass
  `--folders <NAME>...` to restrict to a fixed set.

### Changed

- `inbx` with no subcommand now launches the TUI directly; `inbx tui` remains as
  an equivalent alias. `inbx --account foo` (no subcommand) opens the TUI for
  that account.
- TUI now spawns `inbx_sync::run` in-process (single account, no IPC, no desktop
  notifications) when no `inbx-sync` daemon is detected at startup on
  Linux/macOS. Users running the daemon see no change; the in-process task is
  aborted cleanly on TUI exit (closes #26).
- `inbx-sync` and `inbx sync`: `--folder` renamed to `--idle-folder`. The flag
  now controls only which folder the IMAP IDLE / JMAP EventSource / Graph delta
  push connection watches, not which folders are synced.

### Fixed

- `inbx-store`: enabled SQLite WAL mode + 5 s busy timeout so the TUI and the
  in-process sync task can hold the database open concurrently without
  `database is locked` errors.
- `inbx-sync`: skip `\Noselect` virtual parents (e.g. Gmail's `[Gmail]`) when
  iterating discovered folders — they are not selectable and warned every cycle.
- TUI: hide messages flagged `\Deleted` from the inbox list immediately, even
  before EXPUNGE fires server-side.
- `inbx-sync`: prune local message rows whose UID is no longer present on the
  server (deleted / moved server-side). Previously such rows lingered forever.
  New `Store::folder_uids` helper enumerates locally stored UIDs for the diff.

## [0.5.0] - 2026-05-05

### Added

- `inbx-sync` ↔ `inbx` TUI unix-socket IPC. TUI auto-detects a running sync
  daemon at startup and listens for `FolderUpdated` events instead of running
  its own watch loop. Linux/macOS only; Windows TUI continues to use the
  in-process watch.
- Optional tree-sitter syntax highlighting for `text/x-patch` bodies (gated
  behind `--features tree-sitter`, uses `hjkl-bonsai 0.5`). Grammars are loaded
  on demand in a background thread; the preview panel renders plain text until
  the grammar resolves, then switches to styled output.

### Fixed

- `inbx-sync` now compiles cleanly on Windows (unused-variable errors gated
  inside `#[cfg(unix)]` IPC blocks).

## [0.4.0] - 2026-05-05

### Added

- `inbx cal put <ics-path> --url <calendar> --account <name>` and
  `inbx cal delete <uid> --url <calendar> --account <name>` — CalDAV write paths
  (PUT/DELETE with If-Match etag). Closes the two-way sync slice of #13.
- `inbx cal rsvp <uid> {accept|decline|tentative} --account <name>` — sends a
  METHOD:REPLY for a stored CalDAV event via SMTP.
- CardDAV auto-push on `ContactsStore::upsert` when an account has `[carddav]`
  configured. Fire-and-forget; failures log and continue.
- Homebrew tap auto-publish for `inbx` on tag push. New
  `pkg/homebrew/inbx.rb.in` template + `brew-tap` job in `release.yml` renders
  the formula with the just-uploaded macOS sha256s and pushes it to
  `kryptic-sh/homebrew-tap`. Install with `brew install kryptic-sh/tap/inbx`.
- Alpine `.apk` packaging (x86_64) auto-built from the musl tarball and uploaded
  to GitHub Releases on every tag. Install with
  `apk add --allow-untrusted inbx-*.apk`.

### Changed

- TUI Sieve overlay caches the ManageSieve session across list / get / put
  actions instead of reconnecting each time.
- Extract shared DAV helpers (PROPFIND + XML scrape) into new `inbx-dav` crate
  (consumed by inbx-contacts + inbx-ical).
- CalDAV sync is now etag-aware — fetches only new and changed events via
  calendar-multiget instead of always pulling the full calendar.
- IMAP `fetch_headers` now honors the `since_uid` hint via
  `UID FETCH <since+1>:*` with the RFC 3501 `N:*` quirk post-filter, turning
  steady-state polls from O(folder) into O(new).
- JMAP `create_folder` walks `/`-delimited paths and chains `Mailbox/set` calls
  with `parentId`, producing real nested hierarchies instead of one literal
  top-level mailbox.

## [0.3.2] - 2026-05-04

### Fixed

- **Keyring stored to mock in-memory backend on every platform.** Workspace
  declared `keyring = "3"` with no features enabled — keyring v3 with no backend
  selected falls back to a mock keystore that disappears on process exit.
  `inbx accounts add` printed "password stored in keyring" and succeeded, but a
  separate process (`inbx-sync`, next `inbx tui` invocation) found nothing and
  errored `keyring: No matching entry found in secure storage`. Enables
  `apple-native` (macOS Keychain), `windows-native` (Credential Manager),
  `sync-secret-service` + `crypto-rust` (Linux Secret Service via D-Bus,
  pure-Rust crypto). Existing accounts must re-run `inbx accounts add` after
  upgrade to write a real keyring entry.

## [0.3.1] - 2026-05-04

### Added

- **AUR `inbx-bin` package + auto-publish.** Tag-driven release workflow now
  renders `pkg/aur/PKGBUILD-bin.in` against the just-uploaded x86_64-linux-gnu
  tarball checksum and pushes to the `inbx-bin` AUR repo over SSH. Mirrors the
  hjkl pattern. Requires the org `AUR_SSH_KEY` secret to be granted to this
  repo + the AUR repo itself bootstrapped before the first publish succeeds.

## [0.3.0] - 2026-05-04

### Added

- **CalDAV pull (M24).** New `inbx-ical::caldav` module mirrors the CardDAV
  shape: `discover` walks RFC 6764 (`current-user-principal` →
  `calendar-home-set` → depth-1 PROPFIND for `<calendar/>` resourcetype); `sync`
  issues a `calendar-query` REPORT filtered for `VEVENT` and writes each event
  as `<uid>.ics` under `<data_dir>/inbx/<account>/calendar/`. CLI:
  `inbx cal caldav pull|discover` (parallel to `inbx contacts carddav`).
- **`MailProvider::create_folder` / `delete_folder` / `rename_folder` /
  `subscribe_folder`.** Four new trait methods covering folder management.
  `ImapProvider` delegates to existing `imap::create_folder` etc. free
  functions. `JmapProvider` uses `Mailbox/set` (RFC 8621 §2.5) with `create`,
  `destroy`, and `update` actions. `GraphClient` uses `/me/mailFolders` REST
  (`POST`, `DELETE`, `PATCH`); `subscribe_folder` is a no-op with a
  `tracing::debug!` (Graph has no subscription concept). `MockProvider` stubs
  added to keep the dyn-compat test compiling.
- **`MailProvider::fetch_bodies` bulk body fetch.** Default impl loops
  `fetch_body` one at a time (JMAP, Graph). `ImapProvider` overrides with a
  single `UID FETCH` for all UIDs in one round-trip, restoring the bulk-fetch
  performance the IMAP path had before the unified trait landed.
- **JMAP push in the TUI.** `App::new` spawns a long-lived `do_watch` task that
  dispatches on `account.transport`: IMAP IDLE (RFC 2177), JMAP EventSource (RFC
  8620), or a Graph poll placeholder. Push events post
  `TaskResult::WatchSignal`, which the event loop turns into a `manual_sync` on
  the current folder. Fastmail / Stalwart accounts now get live TUI updates like
  IMAP IDLE accounts. `inbx-sync` shares the same dispatch via an extracted
  `wait_for_change` helper.
- **`MailProvider::expunge_folder` for JMAP and Graph.** TUI expunge now routes
  through `connect_provider` like the other hot-path ops. JMAP runs
  `Email/query` filtered by `inMailbox + $deleted` then `Email/set { destroy }`
  and reports the server's actual destroyed count. Graph is a no-op (returns 0
  with a `tracing::debug!`) since Graph has no per-message deletion flag —
  "delete" in Graph means move-to-DeletedItems.
- **Graph delta polling in the watch path.** Replaces the 5-min sleep
  placeholder with `delta_messages(folder_id, stored_link)` against
  `/me/mailFolders/{id}/messages/delta`. Loads the persisted `delta_link` from
  Store, fetches changes, persists the new link, signals only when messages came
  back, sleeps 75 s between polls. Same shape in both `tui::do_watch` and
  `inbx-sync::wait_for_change`. Errors back off 30 s like the other transports.
  Graph accounts now get near-realtime TUI updates, finishing the JMAP/Graph
  parity sweep (push + expunge + delta).

### Changed

- **TUI watch follows the active folder.** The background push task (IMAP IDLE /
  JMAP EventSource / Graph delta poll) now rebinds whenever the user navigates
  to a different folder — previously it stayed bound to the boot folder, so push
  silently went dark on the new view. `reload_messages` is the chokepoint;
  same-folder reloads are a no-op.
- **`inbx folder` CLI routes through `MailProvider`.** `cmd_folder` previously
  called `connect_imap` directly, breaking on JMAP and Graph accounts. Now uses
  `connect_provider` for all four sub-commands (create / delete / rename /
  subscribe), so the correct backend is invoked automatically.
- **`cmd_fetch` uses bulk `fetch_bodies`.** The per-UID body loop in `cmd_fetch`
  is replaced with a single `provider.fetch_bodies(&pending)` call. IMAP gets
  one `UID FETCH` for all pending UIDs (restores pre-unification bulk perf);
  JMAP and Graph fall back to the default sequential loop with no user-visible
  change.
- **`inbx expunge` CLI routes through `MailProvider`.** Previously called
  `connect_imap` + raw `expunge_folder`, which errored on JMAP / Graph accounts.
  Now uses `connect_provider` like the TUI, so JMAP runs the `Email/set destroy`
  path and Graph reports the no-op.
- **`inbx watch` CLI dispatches on transport.** Graph accounts now run a
  `delta_messages` poll cycle (75 s sleep on no-change, immediate fetch on
  changes) via the new `graph_delta_tick` helper, matching `inbx-sync` and
  `tui::do_watch`. JMAP still forwards to `inbx jmap push`.
- **`inbx draft save` / `mark` / `flag` / `mv` route through `MailProvider`.**
  Four CLI ops ported from raw IMAP to `connect_provider` so JMAP and Graph
  accounts work without erroring. `mark`'s verb → flag mapping was restructured
  to produce `add`/`remove` slices directly. `inbx cp` keeps the raw IMAP
  `UID COPY` path and bails on JMAP / Graph with a clear message —
  `MailProvider` has no copy method (deferred).
- **`inbx fetch` / `inbx fetch --all` unified over `MailProvider`.** Drops the
  special-case forwarding to `cmd_jmap(Fetch)` / `cmd_graph(Fetch)` — the same
  `provider.list_folders` + `provider.fetch_headers` + `provider.fetch_body`
  flow now drives all three transports. `--since N` (days-ago) keeps its IMAP
  `UID SEARCH SINCE` fast path (`MailProvider` has no days-ago filter) and
  warns + falls through on JMAP / Graph. Body fetch goes through
  `provider.fetch_bodies` which IMAP overrides for bulk `UID FETCH` (see Added).

## [0.2.0] - 2026-05-04

### Added

- **JMAP backend (M21).** New `MailProvider` async trait in `inbx-net::provider`
  abstracts the hot-path mail operations (list folders, fetch headers / body,
  set flags, move, send, append draft) over IMAP and JMAP. `JmapClient`
  implements the trait via `Email/query` + `Email/get` + `Email/set` +
  `Email/import` + `Blob/download`. Per-account opt-in via
  `[transport] kind = "jmap"`; existing IMAP-only accounts unchanged. TUI hot
  path (sync, body fetch, flag toggle, move, draft append) routed through
  `connect_provider` so JMAP accounts skip the IMAP path automatically.
- **MS Graph backend (M11).** Third backend over `MailProvider` — `GraphClient`
  implements list_folders / fetch_headers / fetch_body / set_flags (`isRead`,
  `flag.flagStatus`) / move (`/me/messages/{id}/move`) / send (`/me/sendMail`) /
  append_draft. `well_known` mailbox roles map to IMAP special-use. Opt-in via
  `[transport] kind = "graph"`.
- **`provider_id` column on `messages`.** Eliminates the 500-row scan in
  `resolve_jmap_id` / `resolve_graph_id` — backends stash the opaque provider id
  directly. New migration `0006_provider_id.sql` with a partial index (only IS
  NOT NULL rows indexed, IMAP rows pay nothing). `Store::provider_id_for`
  helper; `connect_provider` gains `store: Option<&Store>` so clients carry a
  Store handle for the fast lookup, with a slow-path scan fallback for
  pre-migration rows (logged via `tracing::debug!`).
- **mbox / .eml import-export hardening (M19).** Extracted helpers into
  `apps/inbx/src/mbox.rs`. Real RFC 4155 asctime date formatter (Hinnant
  civil-from-days, no chrono dep) replaces the broken stub that always
  emitted 1970. Bidirectional `Status:` / `X-Status:` ↔ IMAP flag translation
  (R=Seen, F=Flagged, A=Answered, D=Deleted, T=Draft per mutt convention) so
  flags survive a round-trip. `inbx export --eml --uid N` exports a single
  message as raw RFC 5322. `--since` / `--limit` filters on bulk export. Import
  derives flags from headers when present, no longer hardcodes `\Seen`.
- **TUI data-driven key dispatch + auto-rendered help overlay.** New
  `tui::binds` module owns `Action` (~70 variants), `BINDS` static table (action
  / key / desc / category / contexts / gate), `Action::from_key` /
  `Action::invoke` / `Action::all_rows_in`. `handle_list_key` shrank from ~290
  to ~100 lines; pane / receipt / preview gates moved from inline `if` blocks
  into `gate: Option<fn(&App) -> bool>` on each row. Help overlay walks the same
  table — no more hardcoded help text. As a side effect, `N` in Preview now
  actually declines a pending read receipt instead of silently stepping search
  backward (latent bug).
- **Autocrypt 1.1 §4 mutual-mode end-to-end.** New
  `AutocryptPreference { Nopreference, Mutual }` enum. Outbound `Autocrypt:`
  header emits `prefer-encrypt=mutual` when the local
  `PgpConfig.prefer_encrypt_mutual` is set (default true). Incoming parse
  exposes `prefer_encrypt` on the parsed header. Composer auto-encrypt: when the
  peer's stored Autocrypt advertises `Mutual` AND the local account also opts
  in, pre-set `pgp.encrypt + pgp.sign` on a reply.
- **JWZ mailing-list bracket-tag stripping.** `normalize_subject` alternates
  bracket-tag stripping with `Re:` / `Fwd:` / `Re[N]:` prefix stripping in a
  loop, so `Re: [list-foo] Re: [list-bar] hello` collapses to `hello`. Mid-
  string brackets like `Build [#1234] failed` stay intact.
- **WKD positive integration test.** Network-free unit test generates a real
  inbx-managed OpenPGP key, serialises to binary, parses through
  `parse_key_bytes`, asserts the round-trip.
- **`SieveSession` type + `connect_and_auth` factory.** Scaffolding for
  ManageSieve session reuse (TUI overlay-state caching is a follow-up).
- **`cargo deny` CI job.** Runs alongside fmt / clippy / test on every push and
  pull request via `EmbarkStudios/cargo-deny-action`. Surfaces licence +
  advisory regressions at PR time instead of release time.
- **Windows in CI test matrix.** `windows-latest` joins ubuntu + macos as a
  blocking job after first run passed cleanly.
- **`cargo run` launches the TUI by default.** Workspace
  `default-members = ["apps/inbx"]`. `cargo build` / `cargo test` continue to
  act on the whole workspace via `--workspace`.
- **PGP / OpenPGP support (M22).** New `inbx-pgp` crate with a `KeySource` trait
  and two backends:
  - `gnupg`: shells out to `gpg --export` / `--sign` / `--decrypt`, preserving
    gpg-agent + pinentry + smartcard / OpenPGP-card support. No private-key
    extraction.
  - `inbx-managed`: pure-Rust crypto via the `pgp` (rpgp) crate; per-account
    Ed25519 keypair under `~/.local/share/inbx/<account>/pgp/` with the
    passphrase in the OS keyring (service `inbx-pgp`). Default selection:
    `gnupg` when `~/.gnupg/` exists, else `inbx-managed`. Account TOML field:
    `pgp.key_source = "gnupg" | "inbx-managed"` plus `pgp.key_fingerprint`. RFC
    3156 PGP/MIME compose (sign / encrypt / signed-then-encrypted), render-side
    verify + decrypt.
- **Composer PGP flags + TUI toggles.**
  `Composer.pgp = PgpFlags { sign, encrypt }`. TUI chord `Ctrl-G S` toggles
  sign, `Ctrl-G E` toggles encrypt; the composer body title shows `[sign]` /
  `[encrypt]` / `[sign+encrypt]` while either is on. Send path branches to
  `to_mime_with_pgp` when set.
- **`inbx pgp` CLI subcommand**: `keygen`, `list`, `export`, `sign`, `verify`,
  `encrypt`, `decrypt`, `lookup-wkd`. `keygen` writes a default `PgpConfig` if
  the account has none; `lookup-wkd` writes the discovered pubkey to
  `<managed_dir>/<fpr>.pub.asc` so the encrypt path picks it up.
- **Autocrypt 1.1 round trip.** Outgoing mail carries an `Autocrypt:` header
  (binary public key, base64, folded at 76 chars) when an inbx-managed pubkey is
  configured. Incoming `Autocrypt:` headers are parsed, the pubkey is harvested
  into `inbx-contacts.pgp_pubkey`, and the composer pre-toggles encrypt + sign
  on reply when the sender already has a stored pubkey (mutual mode).
- **Sender-key lookup for verify.** `inbx-render::render_message_with_pgp` takes
  an `Option<&dyn PubkeyLookup>`; the contact's stored pubkey is used to verify
  signed mail. Falls back to the user's own key with a tag in `pgp_verify.error`
  when no sender pubkey is stored. `ContactsStore` implements `PubkeyLookup` so
  `inbx-render` stays decoupled from the contacts crate.
- **Web Key Directory (WKD) discovery.** Hand-rolled per
  draft-koch-openpgp-webkey-service — no `pgp-lib` dep, only `sha1` and
  `zbase32`. Tries the advanced URL first
  (`https://openpgpkey.<domain>/.well-known/openpgpkey/<domain>/hu/<hash>`) then
  falls back to direct. CLI uses the per-account proxy via
  `inbx-net::proxy::build_reqwest_client`.
- **JWZ message threading (M12 partial).** Replaces the inline parent-walk in
  `Store::set_threading` with Jamie Zawinski's algorithm. New
  `thread_containers` table (migration `0005_jwz_threading.sql`) tracks every
  Message-ID seen — real or referenced — with denormalised `root_id` for O(1)
  thread lookup. Loose-Subject grouping after normalisation (`Re:` / `RE:` /
  `Re[N]:` / `Fwd:` / `Fw:` stripping). Cycle-resistant via 1000-hop walk-up
  with cycle check. `WITH RECURSIVE` migrates `root_id` across moved subtrees.
- **Phishing heuristics on `Rendered`.** Three warning kinds:
  `ReplyToDomainMismatch`, `LookalikeFromDomain` (Levenshtein-1 against a
  built-in well-known domain list — gmail/google/microsoft/outlook/apple/
  paypal/amazon/github/kryptic.sh), `LinkTextHrefMismatch`. Pure string-walk for
  `<a>` scanning; no regex dep.
- **Read-receipt prompt + RFC 8098 MDN compose (M15+).**
  `inbx-render::Rendered.read_receipt_request` surfaces incoming
  `Disposition-Notification-To`. TUI shows
  `[receipt requested — Y to send / N to decline]` in the preview pane; `Y`
  builds an MDN via `inbx_net::build_mdn`
  (`multipart/report; report-type=disposition-notification`,
  `Disposition: manual-action/ MDN-sent-manually; displayed`) and sends. **No
  auto-send path exists.**
- **Per-account SOCKS5 proxy.** `Account.proxy = ProxyConfig { url, username }`.
  Schemes: `socks5://` (local DNS) or `socks5h://` (remote DNS); credentials
  read from the OS keyring on demand. Wired into IMAP, Sieve, Graph, JMAP, OAuth
  login + refresh. SMTP gracefully degrades with a `tracing::warn!` (lettre 0.11
  has no SOCKS hook — proxychains is the workaround).
- **TUI hjkl-picker overlays (M25).** `<Space>f` folder, `<Space>b` account
  switch, `<Space>m` message-jump, `<Space>a` attachment save. `StashedSource`
  shim adapts the editor-flavoured `PickerAction` to inbx-shaped selections
  (Arc<Mutex<Option<T>>> stash; `select` returns `PickerAction::None`).
- **TUI account-add wizard (M26 part 1).** `<Space>n` opens a 10-field
  `hjkl_form::Form` (name / email / IMAP host:port:security / SMTP
  host:port:security / username / password). Autoconfig prefills IMAP + SMTP
  defaults from `inbx_config::autoconfig::suggest()` after the email field
  blurs. `<Space>s` saves; `<Esc>` cancels. CLI `cmd_accounts_add` unchanged.
- **TUI Sieve-edit wizard (M26 part 2).** `<Space>S` connects to ManageSieve,
  lists scripts, opens a picker. Selecting a script GETs the body and opens an
  `hjkl_form::Form` with a single-line name field plus a 10-row `MultiLineText`
  body field. `<Space>s` PUTs back; on failure the wizard restores so the user
  can retry.
- **hjkl-clipboard for yank / put + attachment paste.** TUI `<Space>y` /
  `<Space>p` chords copy or replace the focused editor's text via the system
  clipboard with OSC 52 fallback for SSH. `Composer::attach_from_ clipboard()`
  accepts pasted PNG (preferred) or text (fallback).
- **hjkl-ratatui spinner during async ops.** Status line prefixes a spinner
  glyph while `app.busy`. Subsequent refactor (see Changed) made the spinner
  actually animate during long ops.
- **`docs/threat-model.md`.** Documents inbx assets, threats covered (lost
  device with / without FDE, multi-user system, network attacker), and deferred
  work (per-account at-rest encryption, plausible deniability, memory
  scrubbing). Linked from PLAN.md.
- **`CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`** at repo root.
  Adapted from sibling hjkl. Disclosure email: `mxaddict@kryptic.sh`.
- **Performance harness (criterion).** `crates/inbx-store/benches/store.rs`
  measures the four PLAN.md hot-path budgets: cold-start proxy (<200 ms), folder
  switch (<50 ms), local search FTS5 (<100 ms / 100k msgs), JWZ threader scaling
  (reference). 100k seed runs once via OnceLock; iterations clone the cheap
  `Store` handle. Baseline: cold-start 0.6 ms · folder switch 0.9 ms · search 39
  ms — all PASS. `docs/perf-budgets.md` records numbers + how to run.

### Changed

- **README brought current** for the cycle: PGP / WKD / Autocrypt highlights,
  RFC 8098 read receipts, JWZ §2 with bracket-tag stripping, mbox/.eml
  import-export, sieve wizard, Graph + JMAP noted as also reachable via the
  default `[transport]` setting.
- **`cmd_import` UID generation** now resumes from `MAX(uid)` for the folder
  instead of restarting at 1 — a second import into the same folder no longer
  collides with prior rows.
- **`zbase32` dep replaced with an inlined encoder** in `inbx-pgp::wkd`. Removes
  the LGPL-3.0+ taint from the binary; the encoder is ~25 lines of standard
  5-bit MSB chunking.
- **TUI event loop refactor.** Long ops (manual sync, body fetch, outbox drain,
  Sieve list / get / put) now spawn onto background tokio tasks and post results
  back via an mpsc channel. Event loop `tokio::select!`s over key events / task
  results / 120 ms tick (only while busy). Fixes a latent issue where the
  Phase-6 spinner only animated _between_ key handlers, never _during_ them —
  the 5-second IMAP fetch left the UI frozen. Concurrency policy:
  refuse-when-busy (`spawn_pending` returns false + status "busy — wait for
  current op"). Multi-op concurrency is a follow-up.
- **Composer headers backed by `hjkl-form`.** Subject / To / Cc / Bcc are now
  fields on a single `hjkl_form::Form` (`Composer.headers`); the body remains a
  standalone `Editor`. New `FocusedEditor<'_>` enum wraps either a
  `TextFieldEditor` (header) or `Editor` (body); callers match on the variant.
  Public getters `subject()/to()/cc()/bcc()` and setters `set_subject()/...`
  replace the four old `pub Editor` fields. `header_cursor(field)` for the
  render layer.
- **hjkl-\* deps on caret-minor pins (`"0.3"`).** Dropped the lockstep `=0.0.x`
  regime; each hjkl crate now versions independently. Workspace block:
  `hjkl-editor`/`-buffer`/`-engine` `"0.3"`, `hjkl-form` / `-picker` /
  `-ratatui` `"0.3"`, `hjkl-clipboard` `"0.5"`, `hjkl-config` `"0.2"`. Workspace
  `crossterm` bumped 0.28 → 0.29 to match what `hjkl-engine 0.3.3` pulls.
- **`ContactsStore` cached on `App`.** Replies no longer re-open the sqlite
  contacts DB on every keystroke. Lazy lookup; failed open is sticky.
- **Path resolution helpers cleanup.** Continued migration off the empty
  `inbx-core` crate (see Removed).

### Removed

- **`apps/inbx-gui` crate.** GUI front-end deferred to a unified kryptic-sh GUI
  shell that will land once `hjkl-editor-gui` (hjkl#8) ships. Workspace member,
  `eframe` / `egui` deps, and release-workflow build steps all dropped. M20
  marked deferred in PLAN.
- **Empty `inbx-core` crate.** Held a single 11-line `Error` enum that was never
  imported. Domain types live in `inbx-config` (`Account`, `AuthMethod`) and
  `inbx-store` (`FolderRow`, `MessageRow`, `OutboxRow`) and that's working.
  Workspace member entry, path-dep, and 10 `inbx-core.workspace = true`
  references in member manifests dropped. PLAN.md captures the decision
  rationale; if a unifying domain layer becomes useful later, reintroduce it
  then.

### Notes

- Public API of `Composer` and `Rendered` gained new fields. Anyone constructing
  them with struct literals will break. Next release MUST bump to `0.2.0` (minor
  pre-1.0 = breaking on 0.x).

## [0.1.2] - 2026-05-03

### Fixed

- Release workflow now adds the matrix target std explicitly via
  `rustup target add` after the `dtolnay/rust-toolchain` step. The action's
  `targets:` input was not actually adding `x86_64-apple-darwin` std on the
  arm64 macOS runner — `rustup toolchain install` saw the toolchain as
  already-installed and skipped the target. The Intel-mac binary failed to build
  in 0.1.0 and 0.1.1 as a result.

## [0.1.1] - 2026-05-03

### Fixed

- Release workflow now skips the `cargo fmt --check` and `cargo clippy` steps in
  the build matrix — those run in CI on every push to main. The redundant Clippy
  step was failing on `x86_64-apple-darwin` (target std issue), which prevented
  the Intel-mac binary from being published in 0.1.0. Aligns with the canonical
  sqeel / hjkl release.yml pattern (build-only).

## [0.1.0] - 2026-05-03

### Changed

- **Path resolution migrated to `hjkl-config` 0.2 (XDG-everywhere).**
  `inbx_config::config_path()` / `config_dir()` / `data_dir()` now route through
  `hjkl_config::config_dir("inbx")` / `data_dir("inbx")` instead of
  `directories::ProjectDirs::from("sh", "kryptic", "inbx")`. macOS users move
  from `~/Library/Application Support/sh.kryptic.inbx/` and
  `~/Library/Preferences/sh.kryptic.inbx/` to `~/.config/inbx/` +
  `~/.local/share/inbx/`. Windows users move from `%APPDATA%\kryptic\inbx\` to
  `~/.config/inbx/` + `~/.local/share/inbx/`. Linux paths unchanged. Replaced
  `directories` workspace dep with `hjkl-config = "0.2"`.
- `pub fn project_dirs()` removed from the `inbx-config` API; replaced with
  `pub fn config_dir()`. The `Error::NoXdg` variant now wraps
  `hjkl_config::ConfigError` (was a unit variant).

### Added

- `inbx --help` now renders an ASCII-art banner (figlet "ANSI Regular" font)
  with the package version inline. Banner lives in `apps/inbx/src/art.txt`,
  embedded via `include_str!`. Regenerate with
  `figlet -f "ANSI Regular" inbx > apps/inbx/src/art.txt`.
- CLI smoke tests: `--version` returns `CARGO_PKG_VERSION`, long-form help
  contains the embedded art block and the version string.

### Changed

- bump hjkl =0.0.39 — adopts Query::dirty_gen; consumer-side change is pin bump
  only. Composer migration to spec::\* still pending Editor<B,H> generic at
  0.1.0.
- bump hjkl =0.0.38 — adopts FoldOp / FoldProvider::apply pipeline;
  consumer-side change is pin bump only. Composer migration to spec::\* still
  pending Editor<B,H> generic at 0.1.0.
- bump hjkl =0.0.37 — adopts spans + search-pattern relocation out of Buffer;
  consumer-side change is pin bump only. Composer migration to spec::\* still
  pending Editor<B,H> generic at 0.1.0.
- bump hjkl =0.0.36 — adopts named-marks consolidation; consumer-side change is
  pin bump only. Composer migration to spec::\* still pending Editor<B,H>
  generic at 0.1.0.
- bump hjkl =0.0.35 — adopts search FSM migration into `hjkl_editor::Editor`;
  consumer-side change is pin bump only. Composer migration to spec::\* still
  pending Editor<B,H> generic at 0.1.0.
- bump hjkl =0.0.34 — adopts Patch C-δ.1 (viewport relocated from Buffer to
  Host); consumer-side change is pin bump only — inbx uses
  `hjkl_editor::runtime::Editor` with `DefaultHost`, no direct
  `buffer.viewport()` reaches. Composer migration to spec::\* still pending
  Editor<B,H> generic at 0.1.0.
- bump hjkl =0.0.33 — adopts Patch C-γ partial; consumer-side change is pin bump
  only. Composer migration to spec::\* still pending Editor<B,H> generic at
  0.1.0.
- bump hjkl =0.0.32 — adopts Patch C-β partial (breaking renames for rect-scoped
  mouse/cursor helpers and ratatui-flavored syntax/style interners, plus new
  `FoldProvider` trait); consumer-side change is pin bump only — inbx has no
  call sites affected. Composer migration to spec::\* still pending Editor<B,H>
  generic at 0.1.0.
- bump hjkl =0.0.30 — adopts Patch C-α (motion vocabulary relocated from
  `hjkl_buffer::Buffer` inherent methods into `hjkl_engine::motions` module);
  consumer-side change is pin bump only. Composer migration to spec::\* still
  pending Editor<B,H> generic at 0.1.0.
- TUI search overlay (`/`) now persists query + results across closes; reopening
  `/` resumes the prior session. Adds `n` / `N` from the main list to jump to
  the next / previous match without reopening the overlay, and shows a `[m/n]`
  match counter in the overlay header. Stash `stash@{0}` (TUI ? help overlay
  refactor) was left untouched: it is stale relative to the post-split TUI
  module layout (af2db79) and conflicts with current `tui/` modules.
- TUI status line now surfaces modal state (`NORMAL` / `INSERT` / `SEARCH` /
  `VISUAL`), the active account + focused folder, an unread count for the loaded
  folder, and a relative "synced Ns ago" age driven by `F` manual sync.
  Transient messages (`app.status`) trail the structured prefix.

### Added

- Workspace skeleton mirroring buffr layout: `crates/` (inbx-core, inbx-net,
  inbx-store, inbx-config, inbx-render, inbx-contacts, inbx-ical, inbx-composer)
  plus `apps/` (inbx TUI, inbx-gui) and `xtask/`.
- Multi-provider mail networking surface in `inbx-net`: generic IMAP+SMTP, Gmail
  XOAUTH2, Microsoft 365 OAuth2 device-code + auth-code flows, groundwork for
  JMAP and Microsoft Graph backends behind a `MailProvider` trait.
- Local store: Maildir-on-disk + SQLite index via sqlx, plus search hooks.
- HTML render pipeline (`inbx-render`) using ammonia + html2text for safe
  text-mode display.
- Composer crate (`inbx-composer`) embedding hjkl-editor (pinned `=0.0.15`) for
  modal message editing.
- Calendar (`inbx-ical`) and contacts (`inbx-contacts`) crates.
- Config crate with `directories` + `keyring` for secret storage.
- Release tooling: release-plz workspace config, Keep a Changelog format, GitHub
  Actions release-plz workflow (publish gated off until first dry-run pass
  clears).

[Unreleased]: https://github.com/kryptic-sh/inbx/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/kryptic-sh/inbx/releases/tag/v0.7.0
[0.6.0]: https://github.com/kryptic-sh/inbx/releases/tag/v0.6.0
[0.5.0]: https://github.com/kryptic-sh/inbx/releases/tag/v0.5.0
[0.4.0]: https://github.com/kryptic-sh/inbx/releases/tag/v0.4.0
[0.3.2]: https://github.com/kryptic-sh/inbx/releases/tag/v0.3.2
[0.3.1]: https://github.com/kryptic-sh/inbx/releases/tag/v0.3.1
[0.3.0]: https://github.com/kryptic-sh/inbx/releases/tag/v0.3.0
[0.2.0]: https://github.com/kryptic-sh/inbx/releases/tag/v0.2.0
[0.1.2]: https://github.com/kryptic-sh/inbx/releases/tag/v0.1.2
[0.1.1]: https://github.com/kryptic-sh/inbx/releases/tag/v0.1.1
[0.1.0]: https://github.com/kryptic-sh/inbx/releases/tag/v0.1.0
