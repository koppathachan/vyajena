## Why

Server 0.13 runs two more binaries on the host: `vyajena-notify` (the push
notifier, the only push key holder) and `refereed` (the game referee).
`tools/build-server.sh` already builds both, but `release-server` publishes only
`vyajena-server` and `rathole`. So a server deploy takes those two from the
release, with provenance, and the other two from a local build, without it.

## What Changes

- **`release-server` publishes all four binaries.** The release is
  `vyajena-server`, `vyajena-notify`, `refereed`, `rathole` and `SHA256SUMS`.
  Each binary gets a build provenance attestation. The workflow checks the file
  list in both jobs, as it does today.
- The release notes list the `gh attestation verify` command for each binary.
- No build change: `tools/build-server.sh` already makes the four binaries.

## Capabilities

### New Capabilities

### Modified Capabilities
- `release-automation`: "Server release files" names five files instead of three.

## Impact

- `.github/workflows/release-server.yml`, `.github/scripts/release-scripts-test.sh`.
- The next `server-v*` tag. Releases already published are unchanged.
- The files still hold no configuration, pin, invite, key or address.
