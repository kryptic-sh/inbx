# Move to `pgp` 0.23

2026-10-27

inbx resolves `pgp` 0.19.0, which holds back the advisory ignores and a
dependency bump. 0.23.0 is a breaking upgrade (checked 2026-12-23): bump `pgp`
and fix its API changes in `inbx-pgp`, then:

- drop the ignores for RUSTSEC-2023-0071, -2026-0387 and -2026-0620 in
  `deny.toml`, whose comments give each one's impact. For -0620 (in
  `curve25519-dalek`'s AVX-512 backend, a wrong scalar multiplication on
  attacker-chosen points: x25519 is unaffected, and at worst ed25519 rejects a
  valid signature; stable builds never compile the backend, and the owner
  decided to ignore it for now), confirm `cargo tree -i curve25519-dalek` shows
  5.1.0 or later;
- bump `rand` in `inbx-pgp` with it. `pgp`'s key builder takes the
  `rand::thread_rng()` of `inbx_managed.rs`, and 0.19 wants `rand` 0.8 where
  0.23 depends on 0.10. A `rand` bump alone fails to build (Dependabot #44,
  checked 2026-10-27; #99 is the open one).

  0.23.0 also pins the pre-release `x448` 0.14.0-pre.12.
