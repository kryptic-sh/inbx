# Mail and protocol features not built

2026-04-26

Planned, none of it built:

- the OAuth device-code flow (only the loopback auth-code flow exists);
- rate limiting: nothing handles a Graph 429 or `Retry-After`, or Gmail's quota;
- IMAP connection reuse: each operation opens its own session through
  `connect_provider`, and only the IDLE loop holds one;
- reading back `APPENDUID` (UIDPLUS) after an IMAP APPEND;
- mailbox quota tracking, and an error that says the mailbox is full;
- suggesting JMAP at account setup where a server offers it;
- `mh` import and export;
- `inbx grep <regex>` across mailboxes (`inbx search` covers the common case);
- verifying, decrypting or producing S/MIME (today it is only detected);
- checking DKIM, SPF and DMARC itself (today the receiving server's verdict is
  shown).
