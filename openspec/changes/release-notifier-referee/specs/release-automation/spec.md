## MODIFIED Requirements

### Requirement: Server release files
On tag `server-v<version>`, `release-server` SHALL build the server, the push
notifier, the game referee and rathole for linux/arm64 with
`tools/build-server.sh`, and, after approval, publish a GitHub Release named
after the tag with exactly five files: `vyajena-server`, `vyajena-notify`,
`refereed`, `rathole` and `SHA256SUMS`, plus a build provenance attestation for
each of the four binaries. The files SHALL hold no configuration, pin, invite,
key or address of the owner's server; the owner's private tooling writes those.
The workflow enforces the file list; the owner verifies the attestations before
deploying.

#### Scenario: Server release published
- **WHEN** the owner approves the `publish` job for `server-v0.2.0`
- **THEN** GitHub Release `server-v0.2.0` has `vyajena-server`, `vyajena-notify`,
  `refereed`, `rathole` and `SHA256SUMS`, and `gh attestation verify refereed
  --repo koppathachan/vyajena` succeeds

#### Scenario: An unexpected file stops the release
- **WHEN** the build's `dist/` holds any file besides those five
- **THEN** the build job fails and nothing is published
