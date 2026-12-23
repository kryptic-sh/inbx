# Performance Budgets

Hot-path budgets for inbx, with measured baselines.

## Budgets & Measured Numbers

| Bench                                                        | Budget  | Measured (mean) | Verdict |
| ------------------------------------------------------------ | ------- | --------------- | ------- |
| Cold start proxy (`from_pool` + migrate + `list_folders`)    | <200 ms | ~0.6 ms         | ✓ PASS  |
| Folder-switch (`list_messages` 200-row limit, 100k messages) | <50 ms  | ~0.9 ms         | ✓ PASS  |
| Local search FTS5 (`search "hello"`, limit 50, 100k indexed) | <100 ms | ~39 ms          | ✓ PASS  |
| JWZ threader ingest — 100 msgs (baseline)                    | —       | ~60 ms          | —       |
| JWZ threader ingest — 1000 msgs (scaling)                    | —       | ~484 ms         | —       |

Numbers captured on 2026-05-03, Linux 6.19 / release build, in-memory SQLite.

## How to Run

```bash
cargo bench -p inbx-store
```

Bench ids, in the order of the table above: `from_pool_list_folders`,
`list_messages_200`, `search_hello_50`, `ingest_100`, `ingest_1000` — all in
`crates/inbx-store/benches/store.rs`.

Criterion HTML reports land in `target/criterion/`.

## Caveats

- **In-memory SQLite**: all benches use `:memory:`. Real-disk numbers are higher
  depending on fsync policy and cold-page cache. These are lower bounds.
- **Cold start budget** (<200 ms): The bench measures only the
  `Store::from_pool` + migration path, not binary startup time. Binary startup
  (linking, dynamic loader, tokio init) adds ~10–50 ms depending on the host;
  this is not measurable with criterion.
- **Threader numbers are old**: they predate `6dc7d90` (2026-08-12), which
  batched the placeholder inserts and moved the root and cycle checks into
  recursive queries. The growth of `ingest_1000` was put down to the per-message
  cycle check; the bench uses a worst-case mix.
- **Memory budget** (<200 MB resident for 100k messages indexed): NOT
  benchmarkable with criterion. Use `valgrind --tool=massif` or `heaptrack` for
  manual profiling:

  ```bash
  heaptrack target/release/inbx-sync
  # or
  valgrind --tool=massif --pages-as-heap=yes target/release/inbx
  ```
