# Backlog

## Write a refactor plan: file sizes, seams and names (asked by the owner, 2026-12-23)

`AGENTS.md` now carries the org-wide rules on file size, seams, splitting and
naming. Write the plan that brings this repo in line with them, as
`docs/plan/NN-file-splits.md`, listed in `docs/plan/00-index.md` (neither exists
yet). No split starts before the plan is reviewed.

Past the limits (over 1,500 production or 3,000 test lines), measured at
`6e1a992` with inline `#[cfg(test)]` modules counted as tests:

| File                          | Production | Tests |
| ----------------------------- | ---------- | ----- |
| `apps/inbx/src/main.rs`       | 4,393      | 212   |
| `apps/inbx/src/tui/app.rs`    | 2,907      | 299   |
| `crates/inbx-net/src/jmap.rs` | 1,697      | 423   |
| `apps/inbx/src/tui/binds.rs`  | 1,625      | 376   |

Between 1,000 and 1,500 production lines, to check for a second responsibility:
`apps/inbx/src/tui/render.rs` (1,263), `crates/inbx-store/src/lib.rs` (1,188).

The plan needs:

- **Seams.** Read each file whole and list its responsibilities; name each new
  module for what it owns. The line counts say where to look, not where to cut.
- **Long functions** that need cutting at their steps, whatever their file's
  size (not measured yet).
- **Names** that break the naming rules, listed from a read of the config keys,
  environment variables, CLI flags, constants, tests and modules (not checked
  yet). Existing names that break the rules are renamed too, each in a commit of
  its own.
- **Order:** one slice per file, set against the other open plans and branches
  that touch the same files. The `hjkl-*` entry under Dependencies may change
  `binds.rs` too.

## Scope PR CI runs to the jobs a change needs (asked by the owner, 2026-11-28)

A pull request runs every CI job, whatever files it touches. Run only the jobs
whose inputs changed, judged from the PR's changed files. Not started.

- **What exists:** pull requests run `ci.yml` in full; no workflow filters by
  path.
- **How, without a new dependency:** a first job lists the PR's changed files
  against its base (`git diff --name-only`) and maps them to the jobs that need
  them, and the other jobs read its outputs in their `if:`. Changes to
  `.github/`, the lockfile or the toolchain pin select everything; in a Cargo
  workspace a changed crate selects its reverse dependencies too. A path-filter
  action such as `dorny/paths-filter` would be a new dependency, which is the
  owner's call.
- **Keep:** pushes to the default branch, tags and scheduled runs still run
  everything. A skipped job says why in the run summary rather than passing
  silently, and since a job skipped by `if:` reports as skipped, required checks
  and any release job's `needs` must tolerate it; one summary job to require is
  the usual answer.

## CI

- **Considered and declined: a `crates-publish` job.** inbx's crates are not
  published to crates.io, so there is nothing for it to publish.
- **Move `AUR_SSH_KEY` and `BREW_SSH_KEY` into the `release` environment.**
  Today both are org-level secrets visible to inbx and the `release` environment
  holds no secrets of its own (checked through the API, names only). The
  `aur-bin` and `brew-tap` jobs already read them as `secrets.<NAME>` inside
  that environment, so moving them needs no workflow change. The owner sets
  them.
- **No verdict job, and no `scoop-bucket` job.** inbx has no job that gives the
  tag run one verdict (the other repos' `tag-release-status`, from the
  `ci-verdict` action), so a skipped or red release job does not fail a named
  check. The release does publish a Windows zip, but no `scoop-bucket` job
  exists yet; adding one is the owner's call.
- **The check jobs use toolchain `stable`, not `rust-toolchain.toml`'s 1.95.0.**
  The `linux`, `windows` and `macos` jobs pass `toolchain: stable` to
  `rust-checks`, which keeps the toolchain CI already tested on, and `build`
  makes the release binaries on stable through `setup-rust-toolchain`. Without
  that input `rust-checks` follows `rust-toolchain.toml`. Moving to the pin
  gives CI and a local checkout the same compiler, but a lint only a newer
  stable has is then not seen until the pin moves, and `build` should move with
  it so the tested compiler is the one that ships. The owner's call.
- **`deny.toml` ignores RUSTSEC-2026-0620 for now.** `curve25519-dalek` 4.1.3
  has a wrong scalar multiplication in its AVX-512 backend. 4.0 to 4.1.3 selects
  it at runtime only on nightly rustc and an x86_64 CPU with avx512ifma and
  avx512vl; 4.2.0 (yanked) needs an explicit
  `--cfg curve25519_dalek_backend="unstable_avx512"`. Patched in 5.1.0 and
  later; 5.0.0 is still affected. The chain is `curve25519-dalek` 4.1.3 <-
  `ed25519-dalek` 2.2.0 (and `x25519-dalek` 2.0.1) <- `pgp` 0.19.0, which also
  depends on `curve25519-dalek` `^4.1.3` directly. `pgp` 0.23.0 (checked
  2026-12-23) requires `curve25519-dalek` `^5.1`, a breaking upgrade from 0.19
  not taken yet. inbx's own and CI builds use stable (rust-toolchain 1.95.0, CI
  `stable`), so they never compile the backend in. Only a nightly rustc would,
  or a stable one given both `RUSTC_BOOTSTRAP=1` and `--cfg nightly`: dalek's
  build script sets `cfg(nightly)` from the channel `rustc -vV` reports, which
  `RUSTC_BOOTSTRAP` does not change, and `src/lib.rs` enables nightly-only
  features under it, so `--cfg nightly` alone fails to compile on stable.
  Impact: wrong scalar multiplication on attacker-chosen points; x25519 is
  unaffected; in the worst case ed25519 rejects a valid signature. The owner
  decided to ignore it. **Drop the ignore** with the upgrade: bump `pgp` to 0.23
  or later, confirm `cargo tree -i curve25519-dalek` shows 5.1.0 or later, and
  remove the entry from `deny.toml`.
- **Add cargo-audit to CI.** (2026-11-28.) The owner wants every kryptic-sh repo
  we own to run both cargo-deny and cargo-audit in CI. This one runs cargo-deny
  in the `linux` job of `.github/workflows/ci.yml` but not cargo-audit. Turning
  it on is `audit: "true"` on that job's `rust-checks` step, which runs plain
  `cargo audit` and fails only on vulnerabilities (unmaintained and yanked
  crates are warnings). cargo-audit does not read `deny.toml`, so the
  vulnerabilities ignored there need the same ignores in a `.cargo/audit.toml`
  first, or the job goes red. Not run yet, so whether it reports others is
  unknown.

## Housekeeping

- **`rustfmt.toml` says `edition = "2021"`, the workspace is edition 2024.**
  `cargo fmt` passes the crate's own edition, so CI formats as 2024, but an
  editor or a bare `rustfmt` that reads the file formats by 2021's rules. Drop
  the line. hjkl has the same.
- **CONTRIBUTING's MSRV policy says `rust-version` tracks current stable.** It
  is 1.95 while CI's stable is newer. Decide which is meant, then change the
  text or the number.
- **There are two backlogs.** `backlog.md` at the root holds the resolved
  2026-08-11 sweep. Check it for anything still open, move that here, and delete
  the file.
- **Migration checksums may depend on line endings (unverified).** There is no
  `.gitattributes`, so a CRLF checkout on Windows changes the text
  `sqlx::migrate!` hashes, and its migration checksums would differ from an LF
  build's. Check which line endings the Windows release was built with before
  adding a `.gitattributes`: forcing LF would change the checksums of a
  CRLF-built release, and existing databases would be refused.

## Dependencies

- **`deny.toml` ignores RUSTSEC-2026-0387 for now.** `crypto-bigint` 0.5 could
  branch on secret values in subtraction, division and Montgomery
  multiplication, and only 0.7.6+ is fixed. The resolved `pgp` 0.19.0 reaches
  0.5 through `elliptic-curve` 0.13 and `cx448`. `pgp` 0.23.0 (checked
  2026-12-23) moves to `crypto-bigint` 0.7, `rsa` 0.10 and `curve25519-dalek`
  5.1, and pins the pre-release `x448` 0.14.0-pre.12. Taking it is a breaking
  upgrade: bump `pgp`, fix its API changes in `inbx-pgp`, and drop the ignores
  for RUSTSEC-2023-0071, -2026-0387 and -2026-0620 that `cargo deny` then no
  longer needs.

- **`rand` stays on 0.8 until `pgp` moves.** `inbx-pgp` hands a
  `rand::thread_rng()` to `pgp`'s key builder (`inbx_managed.rs`), which wants a
  `rand_core` 0.6 `CryptoRng`. Dependabot's rand 0.9 bump (inbx#44) fails clippy
  and tests on exactly that (checked 2026-10-27). The resolved `pgp` 0.19.0
  depends on `rand` 0.8; `pgp` 0.23.0 depends on `rand` 0.10 (checked
  2026-12-23). Bump both together.

- **The `hjkl-*` crates stay on 0.43 until inbx decides how to read keys.** From
  0.46.0 hjkl's TUI crates take ttyr's `KeyEvent` instead of crossterm's:
  `hjkl_engine_tui::crossterm_to_input` became `ttyr_to_input(&KeyEvent)`, and
  `hjkl_vim_tui::handle_key` and `hjkl_picker_tui::handle_key` take a ttyr
  `&KeyEvent`. inbx reads every terminal event through crossterm's `EventStream`
  (`apps/inbx/src/tui/mod.rs`, `splash.rs`), so with only the 0.46 bump
  `apps/inbx/src/tui/keys.rs` fails to build: the header-field and wizard
  `crossterm_to_input` calls, the composer body's `hjkl_vim_tui::handle_key` and
  the six `hjkl_picker_tui::handle_key` arms in `handle_active_picker_key`
  (checked 2026-11-17). hjkl re-exports only `ttyr::event::KeyEvent` (from
  `hjkl-engine-tui`), not `KeyCode` or `KeyModifiers`, and ttyr's `KeyEvent` is
  `#[non_exhaustive]` and built with `KeyEvent::new(KeyCode, KeyModifiers)`, so
  the re-export alone cannot turn a crossterm key into a ttyr one. Two ways
  forward, the owner's call:
  - **Add `ttyr` 0.3 as a direct dependency of `apps/inbx`.** Either convert at
    the boundary (a crossterm-to-ttyr `KeyEvent` function in `keys.rs` feeding
    the three hjkl entry points), or move the TUI's input and drawing to ttyr as
    hjkl and tmxr (commit 00294bf) did, dropping `crossterm` and enabling
    ratatui's backend some other way. The second replaces `EventStream`, raw
    mode and mouse capture in `mod.rs` and `splash.rs`, and `binds.rs`'s key
    types.
  - **No new dependency: skip hjkl's `-tui` key adapters.** Each is a thin
    wrapper over a toolkit-agnostic API that inbx already reaches: convert
    crossterm keys to `hjkl_engine::Input` in inbx (0.43's `crossterm_to_input`,
    about twenty lines), call `hjkl_vim::dispatch_input` plus
    `Editor::emit_cursor_shape_if_changed` for the body, and route picker keys
    to `Picker::cancel`, `accept`, `select_next`, `select_prev`,
    `handle_source_key` and `handle_query_input` as
    `hjkl_picker_tui::handle_key` does. `apps/inbx` then lists `hjkl-vim` and
    `hjkl-engine` (already workspace dependencies) and may drop `hjkl-vim-tui`,
    `hjkl-picker-tui` and `hjkl-engine-tui`. The cost is a copy of hjkl's picker
    key routing that can drift from upstream. Dependabot's per-crate 0.44 PRs
    (inbx#82, #83, #84, #86) cannot go green on their own either: the hjkl
    crates move in lockstep, so each leaves two hjkl versions in the graph. Move
    every `hjkl-*` entry in one change
    (`cargo upgrade --incompatible -p hjkl-<crate>@0.46` for each), then close
    those PRs.

- **`deny.toml` ignores RUSTSEC-2026-0459 for now.** -0459 is the SQLite
  page-cache bug (CVE-2026-119375) in the SQLite that `libsqlite3-sys` bundles;
  only `libsqlite3-sys` 0.39 fixes it. The resolved `sqlx` 0.8.6 cannot use it,
  but `sqlx` 0.9.1 accepts `libsqlite3-sys` below 0.41 (checked 2026-12-23). It
  needs a crafted database plus `-wal` pair, and inbx opens only its own files
  under its data directory. Taking `sqlx` 0.9.1 is a breaking upgrade; make it,
  confirm `libsqlite3-sys` resolves to 0.39 or later, and drop the ignore.

- **`tls.rs` carries `#[allow(deprecated)]` for rustls's ring provider.**
  (2026-12-13.) rustls 0.23.48 deprecated
  `rustls::crypto::ring::default_provider()` because it has no post-quantum key
  exchange, and 0.23.49 deprecates `ClientConfig::builder()`, which
  `-D warnings` turns into an error. The `CLIENT_CONFIG` static in
  `crates/inbx-net/src/tls.rs` now calls `builder_with_provider` with the ring
  provider under a narrow `#[allow(deprecated)]`; ring is the only provider inbx
  builds with. Options: move to `aws-lc-rs` (a C build and a provider change
  across the features of `lettre`, `reqwest`, `tokio-rustls` and sqlx's
  `runtime-tokio-rustls`, since sqlx-core picks aws-lc when that feature is on;
  the owner's call), or take rustls 0.24 or another provider, since upstream
  deprecated ring on purpose, and drop the `allow`. Verified: clippy and tests
  for `inbx-net` pass. `lettre` and `reqwest` use the process default or fall
  back to ring, sqlx uses ring explicitly, and hyper-rustls's `builder()`
  resolves ring from crate features; with aws-lc absent, none can hit rustls's
  ambiguous-provider panic.
- **Unused entries remain in `Cargo.lock`.** `secret-service` 4.0.0, `zbus`
  4.4.0 and `zvariant` 4.2.0 (with their `zbus_*`/`zvariant_*` helpers) are in
  the lockfile but nothing in the build graph uses them (checked with
  `cargo tree -i`). They come from keyring 3.6.3's `crypto-rust` feature, which
  names `secret-service?/crypto-rust` (a weak dependency feature). Cargo's
  lockfile keeps the optional `secret-service` dependency anyway, though nothing
  activates it, so they stay until keyring drops that feature.

## Mail index

- **Local mail can't be flagged, moved or deleted.** This is mail from
  `inbx import` (`LOCAL_UIDVALIDITY`, UIDs from `LOCAL_UID_BASE`), in a server
  folder or a local-only one. `inbx mark`, `mv`, `flag` and `cp` and the TUI's
  flag, move and copy keys refuse it, as they act on the server first.
  `<Space>R` skips it, so it stays counted as unread. `expunge` still drops an
  imported row flagged `\Deleted` (from the mbox `X-Status:` header) from the
  index through `Store::purge_deleted`. Finishing it: apply these actions to the
  index and Maildir alone when the row is local.
- **Migration 0009 marks two rare kinds of synced mail as imported.** It matches
  what `inbx import` wrote: uidvalidity 0, no `provider_id`, a body file, not
  headers-only. So do bodies stored on JMAP or Graph accounts by 0.1.x or older
  (`provider_id` came in 0.2.0) and not refreshed since, and bodies from an IMAP
  server that sends no UIDVALIDITY. Those rows get a new UID, refuse server
  actions and survive sync, which stores the server's copy beside them. The
  index alone cannot tell them from imports.
- **JMAP API replies and downloads have no size cap.** `JmapClient` reads method
  replies with `res.json()` and blobs with `res.bytes()` (`fetch_raw_blob`), and
  `GraphClient` does the same, so a malicious server can exhaust memory. Only
  JMAP push events (`MAX_SSE_RECORD_BYTES`) and ManageSieve responses are
  capped.

## Coverage gaps

- **No test types into the composer through the TUI.** `handle_composer_key`
  (`apps/inbx/src/tui/keys.rs`) passes body keys to `hjkl_vim_tui::handle_key`,
  but nothing builds an `App` in tests (`App::new` needs an account and a
  store), so replacing that call with a no-op left every test green (checked
  2026-10-27). `body_editor_runs_vim_keys` in `inbx-composer` covers the editor
  itself: building it without the vim discipline makes
  `hjkl_vim::dispatch_input` panic.
