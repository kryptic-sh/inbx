# Test harnesses that were planned and not built

2026-04-26

No test reaches a real IMAP, SMTP, JMAP, Graph, OAuth or ManageSieve server.
Planned, and each a new dev-dependency or service, so the owner's call to add:

- integration against a `mailcrab` or `docker-mailserver` fixture;
- recorded HTTP for Microsoft Graph (`wiremock`);
- fuzzing the `mail-parser` boundary on real mail;
- HTML render snapshot tests (`insta`);
- property tests of JWZ threading (`proptest`).
