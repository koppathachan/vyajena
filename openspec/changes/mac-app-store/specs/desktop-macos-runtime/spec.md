## MODIFIED Requirements

### Requirement: Signed, notarized distribution

Release builds of the macOS app MUST be code-signed and distributed through one
or both of two owner-selected paths, and every path MUST declare the App Sandbox
explicitly (on for the Mac App Store, off for the direct `.dmg`):

- **Direct `.dmg` (Developer ID):** signed with a Developer ID identity (team
  `XMVHK3YASX`), notarized by Apple, distributed as a `.dmg`, and **NOT** run
  under the App Sandbox — so the login-Keychain permission dialog stays stable
  across signed rebuilds.
- **Mac App Store (MAS):** signed with an Apple Distribution identity (team
  `XMVHK3YASX`) and a Mac App Store provisioning profile, **run under the App
  Sandbox** (see "Mac App Store build runs under the App Sandbox"), and delivered
  as a signed `.pkg` through App Store Connect. App Store review replaces Apple
  notarization for this path; a MAS `.pkg` is NOT notarized with `notarytool`.

Which path(s) ship is an owner decision (open decision (a)); this requirement
allows either or both. The client enforces its own sandbox state through its
entitlements; Apple's signing and review enforce the distribution identity.

#### Scenario: Direct release artifact is notarized and unsandboxed

- **WHEN** a direct release `.dmg` is produced for distribution
- **THEN** its app bundle is Developer ID signed and passes Apple notarization
  (`stapler validate` succeeds), and it is not sandboxed

#### Scenario: Mac App Store artifact is sandboxed and store-signed

- **WHEN** a Mac App Store `.pkg` is produced for App Store Connect
- **THEN** its app bundle is signed with the Apple Distribution identity and the
  Mac App Store provisioning profile, declares `com.apple.security.app-sandbox`,
  and is delivered as a `.pkg` (not a `.dmg`, not `notarytool`-notarized)

## ADDED Requirements

### Requirement: Mac App Store build runs under the App Sandbox

The Mac App Store build of the macOS app MUST enable the App Sandbox
(`com.apple.security.app-sandbox` = true) and MUST request only the minimum
entitlements it needs: `com.apple.security.network.client` for the core's
outbound gRPC/relay stream. It MUST NOT request incoming-connection
(`network.server`, which is a debug-only Flutter VM-service entitlement),
file-access, camera, or microphone entitlements, because the desktop client has
no outbound video or media-capture path. This is enforced by the client through
its signed entitlements; Apple's App Store review rejects a build whose
entitlements exceed its declared use.

#### Scenario: Sandboxed build reaches the server but nothing else

- **WHEN** the sandboxed MAS build starts and the core opens its engine stream to
  the gRPC server
- **THEN** the outbound connection succeeds under `com.apple.security.network.client`,
  and the bundle declares no incoming-server, file-access, camera or microphone
  entitlement

#### Scenario: Debug VM-service entitlement is absent from the MAS build

- **WHEN** the MAS `.pkg`'s entitlements are inspected
- **THEN** `com.apple.security.network.server` (the debug VM service) is absent,
  present only in `DebugProfile.entitlements`, never in the shipped MAS build

### Requirement: Keystore and data directory work under the sandbox

Under the App Sandbox the macOS client MUST keep storing identity, device-auth,
MLS signature and storage keys in the login Keychain through `OsKeychain`, and
MUST keep the Rust core's data under the application-support path resolved by the
`vyajena/platform` channel — both of which the sandbox redirects into the app's
container. The client MUST NOT require any added file-access entitlement for the
core data directory, since `FileManager`'s application-support URL resolves
inside the container automatically. Because a sandboxed MAS install and a
non-sandboxed `.dmg` install have separate Keychain access groups and separate
data containers, a MAS install MUST be treated as a **separate device**: it does
not read the `.dmg` build's keys or data, so a user moving between the two
re-joins through the existing secondary-device add flow rather than migrating in
place. This is enforced by the client (keystore + data-dir resolution) and the
OS sandbox; the server sees only an ordinary new device Add.

#### Scenario: Sandboxed Keychain roundtrip for a fresh MAS install

- **WHEN** Alice first launches the sandboxed MAS build for profile `alice` and
  the core calls `open_key_store()` → `OsKeychain` → `get_or_create`
- **THEN** the identity, device-auth, MLS-signature, storage and session-token
  keys read and write in the login Keychain under the app's own access group,
  with no key file on disk and no added keychain entitlement beyond the app's
  default group

#### Scenario: Core data resolves inside the container

- **WHEN** the sandboxed MAS build asks the `vyajena/platform` channel for
  `dataDir`
- **THEN** the path resolves under the app's sandbox container application-support
  directory and the core opens its store there, without any user-selected-file or
  added file-access entitlement

#### Scenario: Moving from the .dmg to MAS re-adds as a new device

- **WHEN** Alice has the Developer ID `.dmg` installed and then installs the Mac
  App Store build of the same user
- **THEN** the MAS build sees no existing keys or data (separate container and
  Keychain access group), and Alice adds it as a new secondary device from an
  already-enrolled device through the existing device-add flow, the server and
  member clients verifying the Add against Alice's pinned identity key
