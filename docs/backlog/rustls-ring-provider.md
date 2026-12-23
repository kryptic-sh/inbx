# rustls deprecated the ring provider inbx uses

2026-12-13

rustls 0.23.48 deprecated `rustls::crypto::ring::default_provider()` because it
has no post-quantum key exchange, and 0.23.49 deprecates
`ClientConfig::builder()`. The `CLIENT_CONFIG` static in
`crates/inbx-net/src/tls.rs` calls `builder_with_provider` with the ring
provider under `#[allow(deprecated)]`; ring is the only provider inbx builds
with.

The options:

- Keep ring with the `allow`, as today. Upstream deprecated it on purpose.
- Move to `aws-lc-rs`: a C build, and a provider change across the features of
  `lettre`, `reqwest`, `tokio-rustls` and sqlx's `runtime-tokio-rustls` (sqlx
  picks aws-lc when that feature is on).

Today nothing can hit rustls's ambiguous-provider panic, as aws-lc is absent:
`lettre` and `reqwest` use the process default or fall back to ring, sqlx uses
ring explicitly, and hyper-rustls's `builder()` resolves ring from crate
features.

Recommendation (not an answer): keep ring for now, since nothing is broken and
the move costs a C build across several dependencies.
