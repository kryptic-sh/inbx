# What SMTP does when a proxy is set

2026-12-23

`send_message` does not use `accounts.proxy` ([proxy gaps](proxy-gaps.md)): it
connects directly and logs one warning, which the TUI puts only in its log file.

The options, until SMTP goes through the proxy:

- refuse to send;
- send directly and say so where the user sees it;
- leave it as it is.

Recommendation (not an answer): refuse, since a proxy that is silently skipped
is worse than an error.
