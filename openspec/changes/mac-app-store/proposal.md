> **DEFERRED — DESIGN RECORD. Do not implement from this change.**
> The owner decided on **2026-12-07** NOT to pursue the Mac App Store for now and
> to keep the existing **notarized Developer ID `.dmg`** as the macOS
> distribution, made downloadable via a **GitHub release** (plus a link on the
> site). Rationale: vyajena is **invite-only**, so the App Store's
> discoverability / auto-update / universal-purchase upside is ~nil, and MAS's App
> Sandbox + second review queue + separate-identity container + MAS provisioning
> aren't worth it. This change is kept as the full MAS design so the analysis is
> not lost and stays reviewable (`openspec validate --strict` passes); promote it
> to a build-ready change only on fresh owner approval. The resolved owner
> decisions are recorded under "Owner decisions" below. The **next step** for the
> chosen path — packaging the `.dmg` into a GitHub release — is a separate
> follow-up that needs its own owner go before anything is published; it is NOT in
> this change.

## Why

The macOS client (`desktop-macos`) ships today as a **direct, Developer ID
signed, notarized `.dmg` with no App Sandbox** — decision D5 of that change,
chosen deliberately so the login-Keychain permission dialog stays stable across
rebuilds. The owner explored putting the macOS app in the **Mac App Store** (it
is functionally ready) and then, weighing the cost against an invite-only app's
needs, **deferred it** (2026-12-07) in favour of the `.dmg`-via-GitHub-release
path. This change captures what a MAS move would have required, so the decision
is informed and the work is ready if MAS is ever revisited.

The Mac App Store is a *different distribution path*, not a packaging tweak. It
**requires the App Sandbox**, a specific entitlement set, an App Store Connect
app record, a Mac App Store provisioning profile, and delivery as an Apple
Distribution–signed `.pkg` through App Store Connect (App Store review replaces
Apple notarization). This directly contradicts the `desktop-macos` requirement
"the app MUST NOT run under the App Sandbox in v1", so it is a **material change
to D5** and needs its own owner-approved change.

This change is **spec + exploration only** and now **deferred**. It does **not**
implement the MAS build/upload pipeline and does **no** store-submission or server
operations. It captures the MAS requirements, analyses the sandbox impacts on the
two macOS host dependencies (login Keychain, `~/Library/Application Support/<bundle-id>/core`),
and records the four owner decisions (below), resolved 2026-12-07 as "defer MAS".

No `.proto` files change. No server, relay, mobile-app or core behaviour changes.
The only code eventually touched (in a *later* implementation change, once the
owner decides) is `app/macos` entitlements/signing config and the packaging
script — none of it in this change.

## Owner decisions (resolved 2026-12-07)

- **(a) Scope — DEFERRED.** MAS is **not pursued now**. macOS distribution stays
  the notarized Developer ID `.dmg`, published via a **GitHub release** (+ a link
  on the site). The "in addition to" option (two installs = two parallel
  identities per user, see (d)) was a reason against, not for, a second channel.
- **(b) App Sandbox + entitlements — recorded, not built.** If MAS is ever
  revisited, the intended minimal set is `com.apple.security.app-sandbox` +
  `com.apple.security.network.client` (outbound gRPC/relay stream) and nothing
  else — no incoming-connection, file-access, camera or microphone. Whether an
  explicit `com.apple.security.keychain-access-groups` is needed is left to the
  pre-implementation spike (not needed for the app's own default group). Not built.
- **(c) Bundle id — RESOLVED.** If/when MAS is revisited, reuse the iOS bundle id
  `com.purplechaamba.vyajena` for the App Store Connect record (one record,
  possible universal purchase). The record, the MAS provisioning profile, and the
  *Mac Installer Distribution* cert (the team already has *Apple Distribution*)
  are provisioning follow-ups, created only then.
- **(d) Sandbox feature impacts — HELD (moot while deferred).** The analysis
  stands: under the sandbox the login Keychain (`OsKeychain`) and the core data
  dir redirect into the app container and keep working within a MAS build, but a
  MAS install cannot see a `.dmg` build's keys or data (separate container +
  access group), so moving between them re-joins as a **new device**. This
  install-isolation and the sandboxed-Keychain spike only matter if MAS is
  revisited; held until then.

## What Changes

**Deferred:** the spec deltas below are a design record of what a MAS move would
change. While deferred, nothing is applied — the shipped `desktop-macos`
distribution (notarized `.dmg`, no sandbox) stays as-is, which is the chosen path.

- **Chosen path (not specced here):** keep the notarized Developer ID `.dmg` and
  publish it via a **GitHub release** (+ a site link). Packaging the `.dmg` into a
  GitHub release is the **next step** — a separate, owner-gated follow-up; nothing
  is published without the owner's go.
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
- **Base spec:** `desktop-macos` is archived and `desktop-macos-runtime` is
  promoted to `openspec/specs/`, so this change's `MODIFIED` delta applies
  directly against the promoted "Signed, notarized distribution" requirement.
- **Later implementation change (owner-gated) would touch:** `app/macos/Runner/*.entitlements`
  (MAS variant), the Runner signing config / a new `deploy/desktop/package-mas.sh`,
  and possibly the `vyajena/platform` data-dir comment (the explicit `<bundle-id>`
  subfolder is redundant once the container redirects, harmless to keep). Keys
  (`OsKeychain`) and the core are unchanged.
- **Reused unchanged:** the Rust core, the engine stream, the device-add flow,
  the server, the relay, the proto contract.
- **Build infra:** a MAS build still compiles the core on the shared external-disk
  cargo target → builds stay serialized (existing constraint).
