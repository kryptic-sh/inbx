# Gaps in the SOCKS proxy setting

2026-05-04

With `accounts.proxy` set, IMAP and ManageSieve go through it on an app-password
account. Found by reading the code; none was run.

- **SMTP ignores it.** `send_message` logs one warning. lettre 0.11's transport
  has no SOCKS hook; the workaround is a SOCKS-aware tunnel such as
  `proxychains` or `redsocks`. lettre 0.11.26's
  `AsyncSmtpConnection::connect_with_transport` takes a connected stream, which
  looks enough for a fix with no new dependency (not tried).
- **Graph, JMAP, OAuth and WKD have no SOCKS support.** `reqwest`'s `socks`
  feature is not turned on, so their requests fail. An OAuth account with a
  proxy therefore cannot log in, IMAP included. `ProxyConfig` accepts only
  `socks5` and `socks5h`.
- **A login written in the proxy URL is ignored.** `ProxyConfig.url`'s doc
  comment shows one, but `connect_via_socks` takes only `username` and the
  keyring.
- **An IPv6 proxy address probably fails.** `ProxyConfig::parse` takes the host
  from `Url::host_str`, which keeps the brackets (`[::1]`), and
  `connect_via_socks` looks that up as it is. Read in the code, not tried.
