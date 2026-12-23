# Release the PGP key fixes

2026-12-23

The PGP key fixes (`bf1fd84` to `b79afbf`) are on `main` and not in v0.8.0,
which writes secret keys without a passphrase
([threat model](../threat-model.md#8-a-secret-key-that-was-on-disk-in-plain-text)).
The [refactor plan](../plan/01-refactor.md) starts after the release.

The options:

- cut the release now;
- leave it until the refactor is due to start.

Recommendation (not an answer): cut it now, since anyone who makes a key on
v0.8.0 gets it in plain text.
