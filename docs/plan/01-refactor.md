# 01 — Refactor: files, functions, names and idiom

## Status

Planned on 2026-12-23, asked by the owner. Nothing in the refactor is done. It
starts when the owner says so, after the gate under "Slices, in build order".
The rules are in [AGENTS.md](../../AGENTS.md): "File size", "Finding a seam",
"Splitting is a move", "Naming" and "Rust".

Every production file was read in full at `aba39e0`. Test modules were only
skimmed for their names and shared helpers. Nothing was built or run.

Credentials and tokens stay held as they are in every slice: the keyring service
names and account keys (`inbx`, `inbx-refresh`, `inbx-proxy`, `inbx-pgp`), the
`config.toml` fields, and the key file names under the `pgp` directory.

## Survey

Production and inline-test lines, measured on 2026-12-23. A slice that changes a
listed file measures it again.

| File                              | Prod / tests  | Verdict                                                                                                                                       |
| --------------------------------- | ------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| `apps/inbx/src/main.rs`           | 4,393 / 212   | `cli`, `docgen`, `logging`, `cmd` and `cmd/{accounts,oauth,sync,read,mailbox,compose,outbox,transfer,jmap,graph,contacts,calendar,sieve,pgp}` |
| `apps/inbx/src/tui/app.rs`        | 2,907 / 299   | `app/{compose,unsubscribe,respond,outbox,sieve,message_ops,folders,search,pickers,accounts,preview,selection,sync,watch}`                     |
| `crates/inbx-net/src/jmap.rs`     | 1,697 / 423   | `jmap/{sse,session,email,mailbox,provider}`; download and response checks go into `session`                                                   |
| `apps/inbx/src/tui/binds.rs`      | 1,625 / 376   | `binds/{table,invoke}`; `from_key` and dispatch stay                                                                                          |
| `apps/inbx/src/tui/render.rs`     | 1,263 / 146   | `render/{panes,status,composer,popups}`; `render_path` draws nothing and goes to `message_text`                                               |
| `crates/inbx-store/src/lib.rs`    | 1,188 / 1,136 | `rows`, `snapshot`, `folders`, `messages`, `outbox`, `search`, `maildir`                                                                      |
| `crates/inbx-composer/src/lib.rs` | 867 / 368     | `mime` (building the message) and `reply` (reply and forward)                                                                                 |
| `crates/inbx-render/src/lib.rs`   | 758 / 104     | `pgp_mime` (verify and decrypt) and `sanitize` (HTML)                                                                                         |
| `crates/inbx-sync/src/lib.rs`     | 667 / 273     | `cycle` (one sync pass) and `watch` (waiting for a change); the daemon loop stays                                                             |
| `crates/inbx-ical/src/caldav.rs`  | 550 / 138     | `caldav/index` (the local index file and the diff)                                                                                            |
| `crates/inbx-pgp/src/mime.rs`     | 398 / 189     | `autocrypt` (the header), re-exported from `mime`                                                                                             |
| `crates/inbx-net/src/provider.rs` | 374 / 255     | `ImapProvider` goes to `imap/provider`, as the other two backends sit with their protocols                                                    |
| `crates/inbx-contacts/src/lib.rs` | 303 / 76      | the CardDAV push moves into `carddav.rs`                                                                                                      |
| `apps/inbx/src/tui/mod.rs`        | 400 / 0       | `handle_task_result` moves to `tasks.rs`, which owns `TaskResult`                                                                             |
| `apps/inbx/src/tui/wizard.rs`     | 262 / 121     | two forms: `sieve_wizard` gets its own file; `save_wizard_account` comes in from `keys.rs`                                                    |
| `crates/inbx-config/src/lib.rs`   | 260 / 147     | `secrets` (keyring calls) and `proxy`                                                                                                         |

The other production files were read and have nothing to split; "Left alone"
gives the reason for the larger ones. No test file is near 3,000 lines. The only
other file of size is `.github/workflows/ci.yml` (523 lines, left alone).

### Where the items of `main.rs` go

| Module         | Items                                                                                                                            |
| -------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| stays          | `main`, `cmd_tui`, the `mod` lines                                                                                               |
| `cli`          | the clap types, `tui_hint!`, `LONG_ABOUT`, `MAN_ABOUT`                                                                           |
| `docgen`       | `write_completions`, `man_command`, `write_man`, `write_man_dir`                                                                 |
| `logging`      | `init_logging`                                                                                                                   |
| `cmd` (shared) | `pick_account`, `read_message_raw`, `index_message`, `normalize_crlf`, `format_unix`, `parse_iso8601`, `civil_to_unix`           |
| `cmd/accounts` | `cmd_config`, `cmd_accounts_*`, `prompt`, `prompt_tls_with_default`, `prompt_port`                                               |
| `cmd/oauth`    | `cmd_oauth`                                                                                                                      |
| `cmd/sync`     | `cmd_fetch`, `cmd_fetch_all`, `cmd_watch`, `cmd_sync`                                                                            |
| `cmd/read`     | `cmd_list`, `cmd_show`, `cmd_headers`, `cmd_body`, `cmd_search`, `cmd_thread`, `header_addr`, `truncate`, `format_unix_relative` |
| `cmd/mailbox`  | `cmd_mark`, `cmd_expunge`, `cmd_move_or_copy`, `cmd_copy`, `cmd_flag`, `cmd_folder`, `LOCAL_ONLY`, `refuse_imported`             |
| `cmd/compose`  | `cmd_draft`, `cmd_draft_save`, `cmd_template`, `rebuild_with_attachments`, `cmd_send`, `cmd_unsubscribe`                         |
| `cmd/outbox`   | `cmd_outbox`, `drain_outbox_silent`                                                                                              |
| `cmd/transfer` | `cmd_export`, `cmd_import`                                                                                                       |
| `cmd/jmap`     | `cmd_jmap`                                                                                                                       |
| `cmd/graph`    | `cmd_graph`, `graph_delta_tick`, the delta link helpers                                                                          |
| `cmd/contacts` | `cmd_contacts`                                                                                                                   |
| `cmd/calendar` | `cmd_cal*`, `cmd_ical`, `print_invite`, `url_to_relative_href`                                                                   |
| `cmd/sieve`    | `cmd_sieve`                                                                                                                      |
| `cmd/pgp`      | `cmd_pgp*`, `managed_dir_for`                                                                                                    |

### Where the items of `app.rs` go

| Module        | Items                                                                                                    |
| ------------- | -------------------------------------------------------------------------------------------------------- |
| stays         | `App`, `new`, `Mode`, `Pane`, `LeaderState`, the pending counter, list movement and pane cycling         |
| `compose`     | blank, reply, forward, draft, send, close, templates, clipboard, `prepare_composer_mime`, `do_smtp_send` |
| `unsubscribe` | `unsubscribe_current`, the `mailto:` and `List-Unsubscribe` helpers, `open_url`                          |
| `respond`     | the calendar reply and its state, read receipts                                                          |
| `outbox`      | `OutboxState`, the outbox methods, `do_drain_outbox`                                                     |
| `sieve`       | the Sieve methods, `SieveCache`, `do_sieve_*`                                                            |
| `message_ops` | flags, expunge, mark read, move and copy with their picker state, unread counts                          |
| `folders`     | the folder create, rename and delete dialogs, `list_selectable_folders`                                  |
| `search`      | search and thread state and methods                                                                      |
| `pickers`     | `ActivePicker`, the folder, message and attachment pickers, `save_attachment`, the contacts pane         |
| `accounts`    | account pickers, account switching, OAuth login                                                          |
| `preview`     | `refresh_body`, grammar loading                                                                          |
| `selection`   | reloading and restoring the folder and message selection, `switch_folder`, `jump_to_uid`                 |
| `sync`        | manual sync, body fetch, local sync and the daemon disconnect                                            |
| `watch`       | `respawn_watch`, `do_watch`, `Drop`                                                                      |

## Long functions

Cut after the moves, each in its own commit.

| Function (lines)                                   | Steps                                                                                               |
| -------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| `Action::invoke` (368)                             | one method per comment group: navigation, preview, message, compose, composer, overlays             |
| `Store::apply_snapshot` (231)                      | validate identities, check the reservation, reset on new `uidvalidity`, rekey, insert, prune, count |
| `handle_task_result` (228)                         | one method per `TaskResult` family: sync, body, outbox, sieve, folder, watch and IPC, send          |
| `Threader::ingest` (203)                           | containers, reference chain, direct parent, subject grouping, root update, `thread_id` update       |
| `cmd_contacts` (173), `cmd_accounts_add` (173)     | one function per subcommand; prompt for servers, prompt for auth, save                              |
| `inbx_sync::run` (161)                             | heartbeat task and one `run_account` loop                                                           |
| `cmd_jmap` (154), `cmd_graph` (132)                | one function per subcommand                                                                         |
| `do_watch` (143), `wait_for_change` (118)          | one function per transport                                                                          |
| `cmd_fetch` (133), `cmd_import` (109)              | headers, bodies, notify; read input, split, store each                                              |
| `event_loop` (105), `sync_once` (104)              | key dispatch by context; drain, discover, apply, bodies                                             |
| `verify_detached` (103), `encrypt_to` (97)         | scratch `gpg` home, import, run, read the result                                                    |
| `create_folder` (101), `Server::bind_at` (98)      | `create_mailbox`; stale-socket check, bind, serve one client                                        |
| `cmd_cal_rsvp` (96), `parse_autocrypt_header` (92) | load, build, send; unfold, read attributes, parse the key                                           |
| `caldav::sync` (95)                                | load the index, diff, delete removed, fetch changed, store, save                                    |

Left whole: `main` and `App::new` are a flat dispatch and a struct literal,
`handle_search_key` is one match, and `Action::from_key` gets short when
`KeySpec` gets an enum (slice 36).

## Names

Config keys, environment variables and database columns break no rule, and none
is renamed. The refactor needs no new migration: a column name alone never
justifies one. A migration is worth it only where stored data or its shape must
change, as it may for the `Inbox` rows in the backlog.

A Rust field can change type with no migration (`headers_only` to `bool`). A
field rename needs `#[sqlx(rename)]`; do not add one for looks.

User-visible changes. Each needs a `Breaking` changelog entry and keeps no
alias. clap rejects an unknown flag, so nothing is silently ignored. A service
unit that passes `inbx-sync --folders` will fail to start until edited.

| Old                                          | New                       | Kind       | User changes                  |
| -------------------------------------------- | ------------------------- | ---------- | ----------------------------- |
| `inbx sync --folders`, `inbx-sync --folders` | `--folder`                | flag       | scripts and service units     |
| `inbx fetch --since`                         | `--since-days`            | flag       | scripts                       |
| `inbx jmap watch --interval`                 | `--interval-secs`         | flag       | scripts                       |
| `inbx flag --del`                            | `--remove`                | flag       | scripts                       |
| `inbx folder subscribe --on false`           | `inbx folder unsubscribe` | subcommand | scripts                       |
| `inbx completion <shell>`                    | removed (`--completions`) | subcommand | shell setup that uses the old |
| `inbx pgp keygen --passphrase`               | removed (prompt)          | flag       | scripts that pass it          |
| `inbx oauth set-client --client-secret`      | removed (prompt)          | flag       | scripts that pass it          |

`--remove` and `folder unsubscribe` are taste, not a broken rule: `--del` and
`--on false` work today. The two secret flags go because the command line is
readable by other processes. Removing `--passphrase` ships with gate step (d),
the other with slice 28. `export --since` stays: it takes a time, not a
duration.

With the flags:

- `cmd_flag`'s error text names `--del`; change it with the flag.
- `fetch --since` on JMAP and Graph only warns today, and fetches everything. It
  must fail.

Internal renames:

| Old                                                       | New                                            | Kind        |
| --------------------------------------------------------- | ---------------------------------------------- | ----------- |
| `cmd_move_or_copy`, `cmd_copy`                            | `cmd_mv`, `cmd_cp`                             | function    |
| `Store::get_delta_link`, `get_email_headers`, `get_bytes` | `delta_link`, `email_headers`, `fetch_bytes`   | function    |
| `get_seeded_store`, `get_thread_id`                       | `seeded_store`, `thread_id_of`                 | bench, test |
| `render_path`                                             | `message_text`                                 | function    |
| `truncate` in `render` (it also pads)                     | `fit_width`                                    | function    |
| `open_hjkl_account_picker` (only if decision 1 deletes)   | `open_account_picker`                          | function    |
| `provider::Error::AutoDetect` used for a UID out of range | `UidOutOfRange`                                | variant     |
| `MAX_SSE_RECORD_BYTES`                                    | `SSE_RECORD_MAX_BYTES`                         | constant    |
| `MAX_RESPONSE_LINE_BYTES`, `MAX_LITERAL_BYTES`            | `RESPONSE_LINE_MAX_BYTES`, `LITERAL_MAX_BYTES` | constant    |
| `MAX_RESPONSE_BYTES`, `MAX_RESPONSE_RECORDS`              | `RESPONSE_MAX_BYTES`, `RESPONSE_MAX_RECORDS`   | constant    |
| `BACKOFF` (in `do_watch` and `wait_for_change`)           | `WATCH_RETRY_DELAY`                            | constant    |

No test starts with `test_`. Of 316 test functions, 61 have names of three words
or fewer, mostly labels such as `split_single` and `maildir_info_sorted`. No
slice renames them: each is renamed when its area is next worked on.

Kept: `SieveClient::get_script` and `SieveCmd::Get` follow the protocol's
`GETSCRIPT`.

## Rust idiom

### Lints

No crate has `[workspace.lints]` or `lints.workspace`. Adopt the shared list.
Clippy was not run, so the number of findings is unknown.

Lint attributes: 9
(`git grep -nE '#!?\[(cfg_attr\(.*)?(allow|expect)\(' -- '*.rs'`). None carries
a `reason`.

- `provider.rs`: `probe_well_known`, `fastmail_jmap_session_url` are dead;
  delete.
- `Mode::Visual` is built only by a test; delete it and its `allow`.
- `cmd_accounts_edit`, `Store::index_for_search`: pass a struct, drop the
  `allow`.
- `Threader::ingest`: collapse the `if` and drop the `allow`.
- `tls.rs` `deprecated`: `expect` with the reason already in the backlog.
- `Category::order`, `draw_preview`: build-dependent; keep `allow`, add a
  reason.

### Panics

22 `unwrap`, `expect`, `panic!` and `unreachable!` sites outside test modules.
None of them is reachable from outside input. The indexing panic on a server
date is a bug, in the backlog.

- `unreachable!` after a string `value_parser` (`cmd_mark`, `cmd_accounts_edit`,
  `cmd_ical`): use `ValueEnum` types. `RsvpArg` already exists for the last.
  `accounts add --oauth` is the same kind of string.
- `.find(…).unwrap()` after `pick_account` (`cmd_oauth`, `cmd_pgp_keygen`,
  `cmd_accounts_edit`): add `pick_account_mut`.
- `field_to_header_idx` panics on `Field::Body`; `field_to_header_idx_opt` is
  already there.
- `expect("just connected")` three times: `ensure_sieve_connected` returns the
  client.
- `Method::from_bytes(…).unwrap()` three times: `expect` naming the invariant.

### Errors

- `composer::Error::Pgp(String)` and `oauth::Error::Config(String)` drop the
  source.
- `attach_path` turns an I/O error into `Error::Missing`.
- `ContactsStore`'s `PubkeyLookup` impl returns a store error as `Error::Rpgp`.
- `InbxManagedSource::decrypt` returns `GpgFailed`.
- `jmap::Error::Server { status: 0, .. }` stands for many non-HTTP failures.
- `HOME` is read as a `String` in seven places, in `main.rs`, `app.rs` and
  `inbx-pgp` (`git grep -n 'env::var("HOME")'`). Use `var_os` and `Path`, or
  `inbx_config::data_dir`.

### Types

- `KeySpec`: three `bool`s become a `Prefix` enum.
- `FolderCrudState`: list index 0, 1, 2 becomes an enum of actions.
- `App::busy` repeats `pending_op_count`; make it a method.
- `App::sync_ipc: Option<()>` is a `bool`;
  `contacts_store: Option<Option<Arc<…>>>` is a `OnceCell`.
- `Xoauth2Authenticator::state: u8` is a `bool`.
- `store_flags(op: &str)` takes an enum.
- `search_since` returns an empty list to mean "no filter": return `Option`.
- `MessageRow::headers_only: i64` is a `bool`.
- `SnapshotTransport` exists in `inbx-net` and `inbx-store`; keep one.
- `MailProvider::send` has no caller, and the IMAP one does nothing and returns
  `Ok`: slice 32 deletes it.
- `AuthVerdict::from_str` becomes `impl FromStr`; `apply_snapshot` in
  `inbx-sync` maps rows field by field, so use `From`.

### Async and secrets

- `GnuPgSource` runs `std::process::Command` in `async fn`s, and the TUI signs
  on its event loop: use `tokio::process` or `spawn_blocking`.
- `caldav::sync` and the file commands in `cmd` call `std::fs` in async code.
- `JmapAuth`, `TokenSet` and `AuthMethod` derive `Debug` over a password, tokens
  and a client secret. Write `Debug` by hand to redact. Storage does not change.

### Dead code

No caller outside tests (`git grep -wn <name> -- '*.rs'`):
`imap::fetch_inbox_headers`, `idle::wait_for_new`, `sieve::connect_and_auth`
(and its alias `SieveSession`), `Store::delete_provider_ids_not_in` (and
`folder_provider_ids`, which only it calls), `Store::rekey_opaque_message` (move
its test's assertions onto `apply_snapshot` first), `Composer::subject_text` and
`to_text`.

Also remove `App::reload_outbox_pub`, a public wrapper round `reload_outbox`,
and the `default_client_id` and `default_client_secret` fields in `oauth.rs`,
which are always `None`.

### Duplicates

- Civil-date arithmetic, seven copies (`format_unix`, `civil_to_unix`,
  `format_date_utc`, `mbox::civil_from_unix`, `days_ago_to_imap_date`,
  `parse_jmap_date`, `parse_graph_date`): use `mail_parser::DateTime`, already a
  dependency. It reads time zone offsets, which some copies ignore: test that.
- Outbox drain, five copies (`cmd_outbox`, `drain_outbox_silent`,
  `do_drain_outbox`, `drain_outbox_one`, `sync_once`): goes with the send fix
  (slice 33).
- `index_message` and `inbx_sync::index_in_store`.
- `jmap_id_to_uid` and `graph_id_to_uid`: one hash, same values, since UIDs are
  stored.
- Watching: `cmd_watch`, `do_watch`, `wait_for_change`.
- `inbx sync` and `apps/inbx-sync`: same arguments and the same `init_logging`.
- `mailto:` unsubscribe: the TUI's copy and `inbx-net`'s `unsubscribe`.
- XOAUTH2 string (`sieve` and `oauth`), HTTP client builder (`oauth` and
  `proxy`), the to/cc/bcc loop in `outer_headers`, list wrap-around in `keys.rs`
  and `step_list`.
- 13 popups centre themselves by hand in `render.rs`: one `centered` helper.

## Slices, in build order

### Gate: the PGP fixes, before slice 1

The owner approved these now. They are fixes, not refactor slices: each lands on
its own with a test seen to fail. The [backlog](../backlog.md) describes them.
In this order:

1. (a) The Autocrypt harvest. Releases up to 0.8.0 stored any sender's key
   unchecked, so a stored key counts as unverified until the user confirms it.
   - No contacts migration. A key is confirmed when the row has a key and
     `pgp_seen_unix` is NULL: 0.8.0 always sets the time with a key. This marker
     sits behind one named function with a comment and a test.
   - `lookup_pubkey` returns only confirmed keys. An unconfirmed key does
     nothing, so `maybe_enable_autocrypt` stays off.
   - The user can confirm a stored key or discard it. Without discard, a planted
     key keeps the real one out.
   - Harvesting never touches a confirmed row, and never silently replaces a
     stored key. A changed key can only be warned about.
2. (b) The TUI's recipients, with the To, Cc and Bcc fixes.
   - Recipient keys come from contact keys the user has confirmed, and from
     `*.pub.asc` files in either key directory (`lookup-wkd` output included)
     whose user ID names the address. A To, Cc or Bcc address with no key stops
     the send.
   - Bcc stays in `to_mime` and in the stored outer message,
     `write_outer_headers` included: Graph, JMAP, `inbx send --attach` and
     drafts need it there. The PGP inner part is built without it.
     `send_message` reads every To, Cc and Bcc header, then strips Bcc just
     before SMTP. No store migration.
   - PGP mail gets a real `Date` and a `Message-ID`.
   - A draft with encrypt on is refused. Encrypting it to your own key comes
     here or later.
3. (c) The GnuPG key import.
4. (d) The unencrypted secret keys, in both key directories
   (`<data>/<account>/pgp` and `~/.local/share/inbx/pgp`): encrypt them in place
   with the passphrase, asking for one if there is none, and set mode 0600. A
   keyring failure is an error, not an empty passphrase. Remove
   `pgp keygen --passphrase`, with a `Breaking` entry. Tell users to make a new
   key.
5. (e) The key directory, last, covering both. `pgp.managed_dir` wins when set,
   else `<data>/<account>/pgp`. A secret key in `~/.local/share/inbx/pgp` moves
   to the account its user ID names; one that names none stays, with a warning.
   Public keys left there are still read for recipients. Nothing is deleted, and
   where both directories hold a fingerprint the account's copy wins. The
   `/tmp/inbx-pgp` fallback goes. Before (b), this fix would make the TUI
   encrypt to your own key only and report "sent"; today that send fails.

Then a release. Then the refactor.

### How every slice works

Each slice is one coder and one review. Inside it, one commit per module moved,
function cut or name changed. Every move follows "Splitting is a move": moved by
line range, items re-exported from the old path, inline tests moving with their
items, shared test helpers moved to a test support module in an earlier commit.
New modules use the `x.rs` style.

A move is proven by the old and new line comparison, the same test names before
and after, and the full gate. It must not change behaviour or a public path.

### Moves

1. `tui/mod.rs` becomes `tui.rs`, the only `mod.rs` in the tree. Then
   `handle_task_result` moves to `tasks.rs`.
2. `main.rs`: `cli`, `docgen`, `logging`. Command and man page names unchanged.
3. `main.rs`: `cmd` and `cmd/{sync,read,mailbox,compose,outbox,transfer}`.
4. `main.rs`: `cmd/{accounts,oauth,jmap,graph,contacts,calendar,sieve,pgp}`.
5. `app.rs`: `app/{compose,unsubscribe,respond,outbox,sieve}`. `App` stays in
   `app.rs`; each child has its own `impl App`.
6. `app.rs`:
   `app/{message_ops,folders,search,pickers,accounts,preview,selection,sync,watch}`.
   Update the `save_attachment` line in `docs/threat-model.md`.
7. `binds.rs`: `binds/{table,invoke}`. Update `PLAN.md`.
8. `render.rs`: `render/{panes,status,composer,popups}` and `message_text`.
9. `jmap.rs`: the modules in the survey. `jmap_id_to_uid` stays public.
10. `inbx-store/src/lib.rs`: the modules in the survey, as siblings of `lib.rs`.
11. `inbx-sync`: `cycle`, `watch`. Keep each `cfg` pair together.
12. `inbx-composer`: `mime`, `reply`.
13. `inbx-render`: `pgp_mime`, `sanitize`.
14. `inbx-pgp/src/mime.rs`: `autocrypt`.
15. `inbx-config`: `secrets`, `proxy`. Keyring service names unchanged.
16. `provider.rs`: `ImapProvider` to `imap/provider.rs`.
17. `inbx-contacts/src/lib.rs`: the push helpers to `carddav.rs`.
18. `caldav.rs`: `caldav/index`.
19. `wizard.rs`: `sieve_wizard`; `save_wizard_account` moves in from `keys.rs`.

### Cuts

A cut is proven by putting the pieces back and comparing with the old function.
Nothing builds an `App` in tests, so for slices 20 and 21 that comparison and
the compiler are the only proof. Order of side effects must not change.

20. `Action::invoke`.
21. `handle_task_result` and `event_loop`.
22. `Store::apply_snapshot`: still one transaction; the rollback test proves it.
23. `Threader::ingest`: `tests/threading_jwz.rs` proves it.
24. `cmd`: accounts, contacts, calendar, import.
25. `cmd`: jmap, graph, fetch.
26. The daemon and watch functions: `run`, `sync_once`, `wait_for_change`,
    `do_watch`.
27. `verify_detached`, `encrypt_to`, `bind_at`, `create_folder`,
    `parse_autocrypt_header`, `caldav::sync`.

### Renames

Proven by `git grep` finding the old name only in `CHANGELOG.md`, and the gate.

28. The user-visible changes in "Names", with a parse test each, `README.md`,
    and the `completion` test in `apps/inbx/tests/cli.rs`. The entry names the
    removal of `--client-secret` as breaking.
29. Constants and internal names. Fix the `MAX_SSE_RECORD_BYTES` mention in the
    backlog.

### Sending

Fixes for the Graph and JMAP send bugs. Each change gets a test seen to fail.
Slices 30 to 32 ship in one release: Graph scopes end SMTP sending for a Graph
account until 32 routes it through Graph.

30. Graph: ask for Graph scopes on a Graph account and post the message as
    base64. Such a user signs in again: a `Breaking` entry.
31. JMAP sending: send the `identityId` that RFC 8621 asks for, and keep a Sent
    copy.
32. One send function in `inbx-net`: move the transport `match` of `cmd_send`
    into it, use it for every send (composer, calendar reply, read receipt,
    unsubscribe, outbox), and delete `MailProvider::send`. An IMAP account needs
    no IMAP connection to send.
33. One outbox drain replaces the five. The TUI's keeps "retry everything now";
    the others send only what is due.

### Idiom

Each change of behaviour gets a test seen to fail first.

34. Adopt the workspace lints, fix what they find, and settle the `allow`s.
    After the moves, so fixes do not disturb them.
35. Dead code.
36. `KeySpec`'s `Prefix`.
37. `App`'s fields and `FolderCrudState`.
38. `ValueEnum` arguments, `pick_account_mut` and the other panic sites.
39. The remaining types and `SnapshotTransport`.
40. Errors keep their source.
41. `HOME` and data paths.
42. Dates through `mail_parser::DateTime`.
43. One indexer.
44. One uid hash. Stored UIDs must not change.
45. One watch loop.
46. One daemon entry for `inbx sync` and `inbx-sync`.
47. The remaining duplicates, including `centered`.
48. Redacted `Debug`.
49. No blocking calls in async code.

## What breaks silently here

- `include_str!("art.txt")` is in `LONG_ABOUT` and in the CLI tests: it holds
  only while both stay directly in `src/`. `tui/splash.rs` uses `../art.txt`.
- `local_import_migration_moves_only_imported_rows` uses
  `include_str!("../migrations/0009_local_import_marker.sql")`.
- `provider.rs` and `inbx-sync` tests run
  `migrate!("../inbx-store/migrations")`, relative to the crate. Never edit a
  shipped migration while moving code.
- `cfg` gates to keep on the right items: `inbx-sync` (the two
  `emit_folder_updated` and their callers), `inbx-ipc/src/lib.rs` stubs,
  `tui/app.rs` and `render.rs` (`tree-sitter` is off by default, so lint with
  `--all-features`), `gnupg.rs`.
- `tracing` targets follow the module. The built-in filters name only other
  crates; a user's `RUST_LOG` prefix still matches child modules.
- CI smoke-tests man page names such as `inbx-accounts-add.1`, and no page may
  come from both binaries.
- Docs that name a moved file: `docs/threat-model.md` (References) and `PLAN.md`
  (`binds.rs`).
- No test or CI step filters tests by module path.

## Checks

Per slice: the commands in `AGENTS.md` "This project", including clippy and
tests with `--all-features`, and `cargo deny` and `cargo machete`. Markdown goes
through prettier.

Only CI can prove the Windows and macOS arms: the `not(unix)` IPC stubs, the
non-Unix `emit_folder_updated`, `build.rs` on Windows and the macOS socket path.
CI also runs newer clippy than the pinned toolchain.

No test reaches a real IMAP, JMAP, Graph, OAuth or ManageSieve server. A change
of behaviour in those paths needs a test against a local stub, or a gap noted in
the backlog.

## Order against other work

- No other plan exists.
- The open pull requests are Dependabot's, and touch only manifests and the
  lockfile. They collide with no move.
- The `hjkl-*` entry in the backlog changes `keys.rs`, `splash.rs`, `tui.rs`
  and, if the TUI moves to `ttyr`, the key types in `binds`. Do slices 1, 7 and
  19 first. Those hjkl bumps cannot pass CI alone, so they block nothing.
- The `pgp`, `rand`, `sqlx` and `rustls` upgrades in the backlog change
  `inbx_managed.rs`, `mime.rs`, `autocrypt` and `tls.rs`. Do slice 14 first.
- The PGP fixes in the gate change `app.rs`, the composer and `inbx-pgp`. They
  land first, so the moves carry them.
- The other bugs in the backlog are not part of this plan, except the "Sending"
  slices.
- "Local mail can't be flagged, moved or deleted" adds to `message_ops`,
  `mailbox` and `store`. Do slices 3, 6 and 10 first.

## Left alone

- `graph.rs` (797), `imap.rs` (679), `sieve.rs` (345): one protocol each.
- `tui/keys.rs` (792): key handling, one screen per function.
- `mbox.rs`, `gnupg.rs`, `inbx_managed.rs`, `threading.rs`, `wkd.rs`: one format
  or backend each.
- The `BINDS` table and the clap declarations: declarative lists.
- `ci.yml`: the release jobs `need` the check jobs, so one file is the unit.
- The two phishing checks (`auth.rs` and `phishing.rs`) overlap, but merging
  them changes what the user is warned about. It is feature work.
- SQL migrations, config keys, `INBX_NETWORK_TESTS`: no change.
- No crate is published, so no `Cargo.toml` needs to exclude `AGENTS.md`.

## Decisions for the owner

1. **Two account pickers.** `a` opens a hand-built overlay, `<Space>b` the fuzzy
   picker. Keep both, or bind `a` to the fuzzy picker and delete the overlay
   with its state, key handler, drawing and `Context`. Recommended: delete it.

## Settled

The owner was not asked: `AGENTS.md` or the review of this plan settles these.

- `folder unsubscribe`.
- A contact's new key never silently replaces the stored one. It is warned
  about, and the user can discard the stored key.
- Plain secret keys are encrypted in place, and users are told to make new ones.
- Encrypted drafts are refused until they can be encrypted to your own key.
- `rekey_opaque_message` goes, after its test's assertions move to
  `apply_snapshot`.
- `MailProvider::send` goes; one `inbx-net` function sends.
