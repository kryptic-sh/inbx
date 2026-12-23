# Where the publish secrets live

2026-12-14

`AUR_SSH_KEY` and `BREW_SSH_KEY` are organisation secrets visible to inbx. The
`release` environment admits only `v*` tags and holds no secrets of its own
(checked through the API, names only, 2026-12-23). The `aur-bin` and `brew-tap`
jobs already read them as `secrets.<NAME>` inside that environment, so moving
them needs no workflow change.

Two recorded decisions contradict each other, and these are the options:

- move them into the `release` environment (2026-12-13); the owner sets them;
- keep them as organisation secrets (2026-12-18).

No recommendation: the owner is asked once, for all repositories.
