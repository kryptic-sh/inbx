# Bugs in fetching from JMAP, Graph and ManageSieve

2026-12-23

Found by reading the code; none was tried against a server.

- **`graph fetch` and `jmap fetch` store mail under `Inbox`**, while `inbx list`
  and others default to `INBOX` and match case-sensitively, so they show
  nothing. Fixing it needs a new migration or a lookup that accepts both, for
  rows already stored.
- **ManageSieve uses implicit TLS on port 4190.** `SieveClient::connect` starts
  TLS at once, on the IMAP host, with no setting for port or mode. RFC 5804 has
  a `STARTTLS` command on that port, so a server that follows it should fail the
  handshake.
