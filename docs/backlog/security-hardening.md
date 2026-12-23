# File modes, renderer sandbox and memory scrubbing

2026-05-04

Gaps named in the [threat model](../threat-model.md):

- **Mail data follows the umask.** `Store::open` calls `create_dir_all`, and no
  mode is set on the SQLite files, the Maildir, cached `.ics` events, logs or
  public key files. Under a umask of `022`, other users can read them where the
  directories above allow. Setting the data directory to `0700` on Unix, an
  existing one too, would keep them out of what is in it.
- **No sandbox.** `inbx-render` handles the most hostile input with no seccomp
  or Landlock profile.
- **No memory scrubbing.** inbx does not zero passphrases, key bytes or
  decrypted messages that it holds itself. That needs `zeroize` as a direct
  dependency, which is the owner's call.
