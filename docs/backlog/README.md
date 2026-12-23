# Backlog

Open work only, one line per item: its title, linked to its file in this
directory, and its issue number if it has one. The commit that closes an item
deletes its file and its line.

## Waiting on the owner

- [Which account picker stays](account-picker-overlay.md)
- [When inbx gets a GUI](gui-shell.md) (#4)
- [How inbx reads keys once hjkl takes ttyr's](hjkl-crossterm-keys.md)
- [Where the publish secrets live](publish-secrets-location.md)
- [Release the PGP key fixes](release-pgp-fixes.md)
- [Which Rust version inbx builds with](rust-version-policy.md)
- [rustls deprecated the ring provider inbx uses](rustls-ring-provider.md)
- [What SMTP does when a proxy is set](smtp-proxy.md)

## Security

- [Gaps in the SOCKS proxy setting](proxy-gaps.md)
- [File modes, renderer sandbox and memory scrubbing](security-hardening.md)
- [A server's input can crash inbx or escape its directory](server-input.md)

## Mail

- [A saved draft can't be reopened](draft-reopen.md)
- [Imported mail can't be flagged, moved or deleted](imported-mail.md)
- [Bugs in composing, unsubscribing, contacts and saving mail](message-handling-bugs.md)
- [PGP and Autocrypt bugs](pgp-bugs.md)
- [Bugs in fetching from JMAP, Graph and ManageSieve](server-fetch-bugs.md)
- [TUI bugs](tui-bugs.md)

## Tests

- [Test harnesses that were planned and not built](test-harnesses.md)
- [Paths no test or run has covered](untested-paths.md)

## CI and release

- [The rustfmt edition and migration line endings](build-config.md)
- [Add cargo-audit to CI](cargo-audit-in-ci.md)
- [Scope pull request CI to the jobs a change needs](pr-ci-scope.md)
- [No one check covers the release jobs](release-jobs-verdict.md)
- [A Scoop manifest for Windows](scoop-manifest.md) (#54)

## Dependencies

- [Move to `pgp` 0.23](pgp-upgrade.md)
- [Move to `sqlx` 0.9](sqlx-upgrade.md)

## Not built yet

- [Accessibility and internationalisation](accessibility-and-i18n.md)
- [Composer features: signatures, autocomplete, attachments](composer-features.md)
  (#33)
- [Log redaction, retention and JSON output](logging.md)
- [Mail and protocol features not built](mail-features.md)
- [Notification rules and a status interface](notification-features.md) (#8)
- [More ways to install and update](packaging.md) (#6)
- [TUI features not built](tui-features.md) (#17)
