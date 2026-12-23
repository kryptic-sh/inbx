# No one check covers the release jobs

2026-12-14

`ci-result` gives one verdict over the check, build and rehearsal jobs, and
leaves out the jobs that publish: `github-release`, `aur-bin`, `alpine` and
`brew-tap`. So a skipped or red release job does not fail a named check.

Other repositories do this with a `tag-release-status` job on tag pushes, which
feeds their release jobs to the `ci-verdict` action.
