# The rustfmt edition and migration line endings

2026-12-22

- **`rustfmt.toml` says `edition = "2021"`, the workspace is edition 2024.**
  `cargo fmtv` passes the crate's own edition, so CI formats as 2024, but an
  editor or a bare `rustfmt` that reads the file formats by 2021's rules. Drop
  the line. hjkl has the same.
- **Migration checksums may depend on line endings (unverified).** There is no
  `.gitattributes`, so a CRLF checkout on Windows changes the text
  `sqlx::migrate!` hashes, and its migration checksums would differ from an LF
  build's. Check which line endings the Windows release was built with before
  adding a `.gitattributes`: forcing LF would change the checksums of a
  CRLF-built release, and existing databases would be refused.
