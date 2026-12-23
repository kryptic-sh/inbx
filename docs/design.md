# Design

Why inbx is built the way it is, and the rules a change has to keep. What it
does is in the [README](../README.md).

## Crates and libraries

- **No `inbx-core`.** A crate for the domain types was planned; the types ended
  up in `inbx-config` (`Account`, `AuthMethod`) and `inbx-store` (`FolderRow`,
  `MessageRow`, `OutboxRow`), and the empty crate was dropped in 0.2.0. Add such
  a layer when something needs a home, such as a sync state machine, not before.
- **JMAP is written by hand** over `reqwest`: the `jmap-client` crates churned
  too fast to pin.
- **Search is SQLite FTS5**, not `tantivy`: a second index engine was not worth
  the binary size.
- **PGP is `pgp` (rpgp)**, pure Rust, not `sequoia-openpgp`, which brings C
  dependencies (nettle or OpenSSL).
- **`Cargo.lock` lists `secret-service`, `zbus` and `zvariant` versions that
  nothing builds.** keyring 3.6.3's `crypto-rust` feature names
  `secret-service?/crypto-rust`, and Cargo keeps the optional dependency in the
  lockfile. They stay until keyring drops that feature.

## PGP keys

An account takes its keys from one of two sources. `gnupg` shells out to `gpg`,
for people who already manage keys with it: gpg-agent, pinentry and smartcards
keep working, and inbx never extracts a private key. `inbx-managed` keeps a
keypair of its own, for an e-mail key apart from the identity one, or for people
without GnuPG.

- A contact's new key never silently replaces the stored one. It is warned
  about, and the user can discard the stored key.
- A key harvested from Autocrypt is used only once the user confirms it
  (`ContactsStore::confirm_key`).
- A recipient's key is the confirmed contact key or a `*.pub.asc` file that
  names the address. If both exist and differ, nothing is sent
  (`RecipientKeys`). Your own address is instead served by your signing key,
  when the message is signed or `key_fingerprint` is set and that key can
  receive (`keys_for`).
- A recipient's key input holds exactly one key, in both sources.
- `Bcc` stays in the composed message, and `send_message` strips it just before
  SMTP. So a composed message goes over SMTP only through that function.
- A draft the composer saves with encryption on is encrypted to your own key, or
  not saved.
- A secret key that 0.8.0 or older wrote in plain text is never rewritten on its
  own: it keeps working, inbx says it has no passphrase, and `inbx pgp protect`
  locks it ([threat model](threat-model.md)).

## HTML and a GUI

The TUI renders HTML mail to text with `html2text`, not in a webview. inbx ships
no GUI: the intent is to plug into one GUI shell shared across the kryptic-sh
apps rather than keep GUI glue here ([backlog](backlog/gui-shell.md)). Whether
such a shell shows mail in a webview pane is decided with it.

## Declined and deferred

- **A shared UI crate (`krui`) is deferred.** The apps' domains differ, so
  forced unification would fight each of them later; `hjkl` already holds the
  piece they really share; and extracting costs a sqeel refactor, a delay here
  and version churn. Extract on evidence, when sqeel, inbx and buffr show the
  same widget (issue #5).
- **Out of scope for 1.0:** a calendar app with a calendar UI (invites, RSVP and
  CalDAV over the CLI are in), a contacts manager beyond the address book and
  CardDAV, an RSS reader, mobile, a web client, and a webmail server.
- **A `crates-publish` job.** No crate is published to crates.io, so there is
  nothing for it to publish.
- **`inbx pipe`.** `inbx send` reads a message from stdin, so it is the pipe
  target.
