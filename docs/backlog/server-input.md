# A server's input can crash inbx or escape its directory

2026-12-23

Found by reading the code at `aba39e0`; not reproduced, no test.

- **A folder named `..` leaves the account directory.** `Store::maildir_for`
  replaces only `/`, so on Linux and macOS that name escapes by one level, and
  on Windows `\` allows full traversal. The name comes from the server.
- **A server date with month 14 or more panics.** `parse_jmap_date` and
  `parse_graph_date` index `days_in_month` with it.
- **JMAP and Graph replies and downloads have no size cap.** `JmapClient` reads
  method replies with `res.json()` and blobs with `res.bytes()`
  (`fetch_raw_blob`), and `GraphClient` does the same. Only JMAP push events
  (`MAX_SSE_RECORD_BYTES`) and ManageSieve responses are capped.
