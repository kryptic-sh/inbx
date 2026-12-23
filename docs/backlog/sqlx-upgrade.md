# Move to `sqlx` 0.9

2026-11-17

`deny.toml` ignores RUSTSEC-2026-0459, a page-cache bug in the SQLite that
`libsqlite3-sys` bundles; its comment gives the impact. Only `libsqlite3-sys`
0.39 fixes it. The resolved `sqlx` 0.8.6 cannot use that, and `sqlx` 0.9.1
accepts `libsqlite3-sys` below 0.41 (checked 2026-12-23).

Taking 0.9.1 is a breaking upgrade: make it, confirm `libsqlite3-sys` resolves
to 0.39 or later, and drop the ignore.
