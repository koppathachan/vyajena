## 1. Release workflow

- [x] 1.1 `release-server.yml`: package and checksum `vyajena-notify` and
  `refereed` with the server and rathole; check the five-file list in the build
  and publish jobs; attest all four binaries; upload them and list their
  `gh attestation verify` commands in the notes.
- [x] 1.2 `release-scripts-test.sh` (`release-automation/server-release-files`):
  expect the five-file list twice and an attestation for each binary.
- [x] 1.3 `release-scripts-test.sh` passes; `openspec validate
  release-notifier-referee --strict` passes.
