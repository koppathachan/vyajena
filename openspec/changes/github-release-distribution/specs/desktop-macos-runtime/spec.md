## MODIFIED Requirements

### Requirement: Signed, notarized distribution

Release builds of the macOS app MUST be signed with a Developer ID identity
(team `XMVHK3YASX`) and notarized by Apple, and distributed as a `.dmg`. The app
MUST NOT run under the App Sandbox in v1, so the login Keychain permission
dialog stays stable across signed rebuilds. The `.dmg` MUST be produced in CI
(not only by a manual local run) and delivered through a GitHub Release
(capability `app-distribution`). The v1 `.dmg` MAY be arm64-only (Apple
Silicon); a universal arm64+x86_64 build is a later step, gated on the CI
runner's toolchain.

#### Scenario: Release artifact is notarized

- **WHEN** a release `.dmg` is produced for distribution
- **THEN** its app bundle is Developer ID signed and passes Apple notarization
  (`stapler validate` succeeds), and it is not sandboxed

#### Scenario: CI produces and publishes the dmg

- **WHEN** the `release-app` workflow runs for an `app-v*` tag on the macOS runner
- **THEN** it builds, Developer ID signs, notarizes and staples the `.dmg`, and
  the release job attaches it to the GitHub Release for that tag
