# Which Rust version inbx builds with

2026-12-13

The `linux`, `windows` and `macos` jobs pass `toolchain: stable` to
`rust-checks`, and `build` makes the release binaries on stable, not on
`rust-toolchain.toml`'s pin. CONTRIBUTING's MSRV policy says `rust-version`
tracks current stable, but it is the pinned channel, which CI's stable is ahead
of.

The options:

- CI and `build` follow the pin: CI, the release and a local checkout use one
  compiler, but a lint only a newer stable has is not seen until the pin moves.
- CI and the release stay on stable, as today.

Either way CONTRIBUTING's text or `rust-version` is then corrected to match,
which is ordinary work, as is the MSRV job that was planned and not added: no CI
job builds with `rust-version`.

Recommendation (not an answer): follow the pin, so a local run reports what CI
reports.
