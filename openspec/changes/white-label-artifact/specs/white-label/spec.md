## ADDED Requirements

### Requirement: Build-time artifact profile
A build's per-publisher identity SHALL come from a build-time **artifact profile**, not
hard-coded in source: the application/bundle id, app name and display name, icon and
branding assets, and safety-contact. The Android `applicationId`/`namespace`
SHALL come from a Gradle property; the iOS bundle id (for the `Runner`, the
`NotificationService` extension, and tests) SHALL come from an xcconfig variable; the
app name, display name and safety-contact SHALL come from a generated Dart config /
`--dart-define`; branding assets SHALL come from a configurable assets directory. The
same source tree SHALL compile to any publisher's artifact by supplying a different
profile, with no source edits.

#### Scenario: Two publishers from one source
- **WHEN** two operators build the app, each with their own artifact profile
- **THEN** each build carries its own bundle id, name, icon and safety contact, from the
  same unmodified source tree

#### Scenario: No hard-coded publisher identity
- **WHEN** the source tree is inspected
- **THEN** the bundle id, app name and safety contact are read from the profile, not
  literal in Gradle/xcodeproj/Dart source

### Requirement: Push identity stays externalized and bound to the artifact
Push credentials SHALL remain outside the repository (Android `google-services.json`,
iOS APNs `.p8`, server `credentials_dir` with `apns_team_id`/`apns_topic`). A server's
`apns_topic` SHALL equal its app's bundle id, and its Apple Team / Firebase project
SHALL match that app. The server SHALL check this binding at startup and, on a mismatch,
SHALL log a clear warning naming the mismatch but SHALL still start — a dev or local
build with no push configured must be able to run (resolved 2026-12-06, owner: warn, do
not refuse). The warning exists because a mismatch makes push silently fail.

#### Scenario: Binding holds
- **WHEN** a publisher's server config sets `apns_topic` equal to its app's bundle id
  with matching credentials
- **THEN** the binding check passes and push works

#### Scenario: Binding mismatch
- **WHEN** a server's `apns_topic` does not equal its app's bundle id
- **THEN** the startup binding check logs a warning naming the mismatch and the server
  still starts, rather than push silently failing later with no signal

### Requirement: Change the artifact, never the protocol
A white-label build SHALL change only the artifact profile. It SHALL compile the
unmodified `protocol/` and `proto/` contract (negotiating a common protocol version per
federation) and SHALL NOT alter the wire ceilings, the group-context extension ids,
signing labels, certificate-check rules, or the MLS ciphersuite. Two builds that differ
only in their artifact profile SHALL remain protocol-compatible and able to federate.

#### Scenario: White-label build federates with the original
- **WHEN** an operator ships a build that changes only the artifact profile
- **THEN** it speaks the same protocol as the original app and can share an MLS group
  across servers

#### Scenario: Altering the protocol breaks compatibility (and is out of profile scope)
- **WHEN** a build changes a `protocol/` constant such as a wire ceiling
- **THEN** that is not a profile change; it is a protocol fork and may break federation
  with other builds
