# Tasks: failed-key-lookup

- [x] 1.1 A failed lookup leaves the commit or Welcome queued and slows the reconnects.
  Tests `// spec: key-directory/a-failed-key-lookup-decides-nothing` (new user, changed
  key, lobby, named group, DM) and `// spec: client-runtime/no-commit-is-skipped`.
- [x] 1.2 A Welcome is opened without keeping a change, and the KeyPackage goes with the
  join. Tests `// spec: group-membership/an-unfinished-join-keeps-the-invite` (lobby,
  named group, DM).
