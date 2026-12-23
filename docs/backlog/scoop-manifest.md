# A Scoop manifest for Windows

2026-12-14

The release publishes a Windows zip and its checksum, but `ci.yml` has no
`scoop-bucket` job, so `scoop install` does not work. Add the manifest template
and that job (issue #54). `SCOOP_SSH_KEY` is already an organisation secret
visible to inbx.
