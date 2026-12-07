# desktop-macos-runtime Specification

## Purpose
TBD - created by archiving change desktop-macos. Update Purpose after archive.
## Requirements
### Requirement: macOS build path

The project MUST build the Rust core and `bridge/` for macOS through a cargokit
desktop build path driven by the `app/macos` Flutter runner, producing a native
macOS application that embeds the device core. The core (`client/`) compiles for
the `aarch64-apple-darwin` / `x86_64-apple-darwin` targets without
platform-specific source changes.

#### Scenario: macOS app builds and launches the core

- **WHEN** a developer runs `flutter build macos` in `app/`
- **THEN** cargokit compiles `bridge/` for the host macOS target, the build
  succeeds, and the launched app initializes the Rust core over
  flutter_rust_bridge

### Requirement: Desktop identity lives in the macOS Keychain

The macOS client MUST store identity, device-auth, MLS signature and storage
keys only in the macOS login Keychain through the existing `OsKeychain`
(`client/src/keystore/os.rs`, `keyring` crate). It MUST NOT write keys to a
0600 key file unless the operator explicitly opts in, matching the mobile
invariant. This is enforced by the client: `open_key_store()` routes
`#[cfg(not(any(ios, android)))]` to `OsKeychain`.

#### Scenario: Keys resolve to the login Keychain

- **WHEN** the macOS client initializes its keystore for profile `alice`
- **THEN** `open_key_store()` returns an `OsKeychain` backed by the login
  Keychain, and no key material is written to disk in plaintext

### Requirement: Persistent connection without push

The macOS client MUST stay live by holding the engine's streaming RPC open and
recovering missed messages through the existing catch-up (re-ping on stream
close plus sweep); it MUST NOT depend on APNs or any push path in v1. The server
is unchanged and sees the desktop as an ordinary streaming client.

#### Scenario: Reconnect recovers missed messages

- **WHEN** Alice's macOS client loses its network connection while Bob sends
  messages, then the connection returns
- **THEN** the engine reconnects, the sweep fetches the messages Bob sent while
  it was offline, and they are delivered in order with none dropped

### Requirement: Desktop joins only as a secondary device

A macOS device MUST join an existing user only as a secondary device added from
an already-enrolled device of that user, through the existing device-add flow;
it MUST NOT create a fresh bootstrap identity on its own. Commit authority is
unchanged: the Add of the desktop's device leaf is authored by one of the user's
existing devices, and both the server and every client verify it against the
user's pinned identity key.

#### Scenario: macOS device added from Alice's phone

- **WHEN** Alice adds her macOS device from her already-enrolled phone
- **THEN** the phone authors the Add commit for the desktop's leaf, the server
  and the other member clients accept it under the existing commit-authority
  check, and the desktop joins without a new bootstrap invite

#### Scenario: Desktop cannot self-bootstrap

- **WHEN** a macOS device starts with no existing device of its user enrolled
- **THEN** it MUST NOT mint a new user identity or bootstrap on its own, and it
  waits to be added as a secondary device

### Requirement: No outbound video on desktop in v1

The macOS client MUST NOT provide an outbound path for video messages in v1. For
every media type the app otherwise supports, the macOS client MUST receive and
render it fully, including MP4 video sent by other devices; only the send path
for video is withheld.

#### Scenario: Receive video, no send path

- **WHEN** Bob sends a video message and Alice views it on her macOS client
- **THEN** Alice's client downloads and plays the MP4, while Alice's client
  exposes no path to send a video of her own

### Requirement: Signed, notarized distribution

Release builds of the macOS app MUST be signed with a Developer ID identity
(team `XMVHK3YASX`) and notarized by Apple, and distributed as a `.dmg`. The app
MUST NOT run under the App Sandbox in v1, so the login Keychain permission
dialog stays stable across signed rebuilds.

#### Scenario: Release artifact is notarized

- **WHEN** a release `.dmg` is produced for distribution
- **THEN** its app bundle is Developer ID signed and passes Apple notarization
  (`stapler validate` succeeds), and it is not sandboxed

