# PGP and Autocrypt bugs

2026-12-23

Found by reading the code at `aba39e0`; not reproduced.

- **The `gnupg` source may pick someone else's key as signer.** It lists public
  keys, and without `key_fingerprint` the TUI takes the first one
  (`signer_for`). A draft save and a reply's automatic flags refuse instead; a
  send with PGP switched on by hand does not.
- **Autocrypt is easy to miss.** TUI body fetches never harvest it. A daemon
  without `--notify` only logs a changed key.
- **Non-ASCII names and subjects break the headers of signed and encrypted
  mail.** `write_outer_headers` writes `From`, `To`, `Cc` and `Subject` as they
  are, with no RFC 2047 encoding.
