## Why

The macOS client (`desktop-macos`) ships today as a **direct, Developer ID
signed, notarized `.dmg` with no App Sandbox** — decision D5 of that change,
chosen deliberately so the login-Keychain permission dialog stays stable across
rebuilds. The owner now wants the macOS app in the **Mac App Store** and reports
it is functionally ready.

The Mac App Store is a *different distribution path*, not a packaging tweak. It
**requires the App Sandbox**, a specific entitlement set, an App Store Connect
app record, a Mac App Store provisioning profile, and delivery as an Apple
Distribution–signed `.pkg` through App Store Connect (App Store review replaces
Apple notarization). This directly contradicts the `desktop-macos` requirement
"the app MUST NOT run under the App Sandbox in v1", so it is a **material change
to D5** and needs its own owner-approved change.

This change is **spec + exploration only**. It does **not** implement the MAS
build/upload pipeline and does **no** store-submission or server operations. It
captures the MAS requirements, analyses the sandbox impacts on the two macOS
host dependencies (login Keychain, `~/Library/Application Support/<bundle-id>/core`),
and **flags four owner decisions** (below) rather than guessing them.

No `.proto` files change. No server, relay, mobile-app or core behaviour changes.
The only code eventually touched (in a *later* implementation change, once the
owner decides) is `app/macos` entitlements/signing config and the packaging
script — none of it in this change.

## Open decisions (owner-owed — this change does NOT resolve them)

- **(a) Scope — MAS instead of, or in addition to, the direct `.dmg`.** Keep both
  distributions (sandboxed MAS build + non-sandboxed Developer ID `.dmg`), or
  move to MAS only? They are *separate installs* with separate Keychain/data
  containers (see (d)), so "in addition to" means two parallel identities per
  user, not one app with two download buttons.
- **(b) App Sandbox + exact entitlements.** Recommended minimal set:
  `com.apple.security.app-sandbox` + `com.apple.security.network.client`
  (outbound gRPC/relay stream). No incoming-connection, file-access, camera or
  microphone entitlements (desktop has no outbound video/capture). Owner to
  confirm whether an explicit `com.apple.security.keychain-access-groups` is
  wanted (not needed for the app's own default group — to be confirmed by a
  spike, not assumed).
- **(c) App Store Connect record / bundle id / provisioning.** Reuse the iOS
  bundle id `com.purplechaamba.vyajena` (one App Store Connect record, possible
  universal purchase) or a distinct macOS bundle id? Either way MAS needs: an App
  Store Connect app record, a Mac App Store provisioning profile, the existing
  *Apple Distribution* cert (team `XMVHK3YASX` already has it) plus a *Mac
  Installer Distribution* cert, and a signed `.pkg`.
- **(d) Sandbox feature impacts on keys + data.** The app keeps keys in the login
  Keychain (`OsKeychain`) and data under `~/Library/Application Support/<bundle-id>/core`
  via the `vyajena/platform` channel. Under the sandbox both are *redirected into
  the app container* and keep working **within the MAS build**, but a MAS install
  cannot see a `.dmg` build's Keychain items or data — so a user moving from the
  `.dmg` to MAS re-joins as a **new device** (no in-place migration). Owner must
  accept this, and a spike must confirm the sandboxed Keychain roundtrip before
  any implementation.

## What Changes

- **Amend `desktop-macos` D5 (distribution).** Re-scope the existing
  "Signed, notarized distribution" requirement so its **no-App-Sandbox** clause
  applies to the **direct `.dmg`** path only, and add a **Mac App Store
  distribution** path that runs **under the App Sandbox**, is signed with Apple
  Distribution + a MAS provisioning profile, and ships as a `.pkg` through App
  Store Connect.
- **Add the App Sandbox entitlement contract** for the MAS build (sandbox on,
  network-client on, nothing else), replacing the Release entitlements' current
  no-sandbox stance *for the MAS variant only*.
- **Add a sandbox-compatibility requirement** that the login-Keychain keystore
  and the core data directory keep working under the container, and that the
  install-isolation consequence (no cross-distribution migration) is explicit.
- **Spec + design only.** The build/signing/upload pipeline, the App Store
  Connect record, and provisioning are **owner-gated follow-ups**, not built here.

## Capabilities

### New Capabilities
<!-- None. MAS distribution amends the existing desktop-macos-runtime capability
     rather than introducing a new one. -->

### Modified Capabilities
- `desktop-macos-runtime`: re-scopes the distribution requirement to cover a Mac
  App Store path (App Sandbox, Apple Distribution + MAS provisioning, `.pkg` via
  App Store Connect) alongside the existing direct `.dmg`, and adds the sandbox
  entitlement contract and the sandbox-compatibility requirement for keys and the
  data directory.

## Impact

- **Spec/design only now.** `openspec/changes/mac-app-store/` (this change). No
  source changes in this change.
- **Archive ordering:** `desktop-macos-runtime` is not yet promoted to
  `openspec/specs/` (the `desktop-macos` change is still active). This change's
  `MODIFIED` delta assumes `desktop-macos` archives **first**; if MAS is approved
  before `desktop-macos` archives, fold these deltas into `desktop-macos` instead.
- **Later implementation change (owner-gated) would touch:** `app/macos/Runner/*.entitlements`
  (MAS variant), the Runner signing config / a new `deploy/desktop/package-mas.sh`,
  and possibly the `vyajena/platform` data-dir comment (the explicit `<bundle-id>`
  subfolder is redundant once the container redirects, harmless to keep). Keys
  (`OsKeychain`) and the core are unchanged.
- **Reused unchanged:** the Rust core, the engine stream, the device-add flow,
  the server, the relay, the proto contract.
- **Build infra:** a MAS build still compiles the core on the shared external-disk
  cargo target → builds stay serialized (existing constraint).
