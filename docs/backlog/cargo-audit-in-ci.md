# Add cargo-audit to CI

2026-11-28

The owner wants every kryptic-sh repository we own to run both cargo-deny and
cargo-audit in CI. This one runs cargo-deny in the `linux` job of
`.github/workflows/ci.yml` but not cargo-audit.

Turning it on is `audit: "true"` on that job's `rust-checks` step, which runs
plain `cargo audit` and fails only on vulnerabilities (unmaintained and yanked
crates are warnings). cargo-audit does not read `deny.toml`, so the
vulnerabilities ignored there need the same ignores in a `.cargo/audit.toml`
first, or the job goes red. It also needs RUSTSEC-2026-0724, which `deny.toml`
does not list: `zbus` 4 is only in `Cargo.lock`, through the `crypto-rust`
feature of `keyring` 3, and no build compiles it. On 2026-12-28 `cargo audit`
reported those five vulnerabilities and no other.
