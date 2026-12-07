> **DEFERRED (2026-12-07).** The owner deferred the Mac App Store and kept the
> notarized `.dmg` (to be published via a GitHub release). This design is retained
> as the MAS analysis for a possible future revisit; nothing here is built. See
> proposal.md "Owner decisions".

## Context

`desktop-macos` ships the macOS client as a direct, Developer ID signed,
notarized `.dmg` with **no App Sandbox** (its decision D5), chosen so the login-
Keychain permission dialog stays stable across rebuilds (ties to D1). The owner
explored putting the app in the **Mac App Store**, which mandates the App Sandbox — a
material change to D5. This design records the MAS requirements, analyses the
sandbox impact on the two host dependencies the app actually has (the login
Keychain and the core data directory), and frames the four open owner decisions.

Grounded in the current code (worktree off `origin/main`):

- `app/macos/Runner/Release.entitlements` has **no** `com.apple.security.app-sandbox`;
  it declares only `com.apple.security.network.client`. `DebugProfile.entitlements`
  adds `allow-jit` and `network.server` (Flutter's debug VM service).
- `deploy/desktop/package-macos.sh` does Developer ID codesign (hardened runtime,
  no sandbox) → `.dmg` → `notarytool` → `stapler`. There is **no** MAS packaging.
- `app/macos/Runner/MainFlutterWindow.swift` → `CoreDataDir.prepare()` resolves
  `FileManager`'s `.applicationSupportDirectory` and appends `<bundle-id>/core`;
  its comment explicitly assumes the app is **not** sandboxed and uses the shared
  `~/Library/Application Support`.
- Keys live in the login Keychain via `OsKeychain` (`keyring` 4.2), service
  `vyajena2` — unchanged across platforms.

This change is **spec + exploration only**: no pipeline, no store ops, no server ops.

## Goals / Non-Goals

**Goals:**
- Specify what a Mac App Store build of the existing macOS client must satisfy
  (sandbox, entitlements, signing, provisioning, delivery) without building it.
- Analyse the sandbox impact on the login Keychain and the core data directory and
  state the install-isolation consequence explicitly.
- Surface the four owner decisions crisply so the owner can answer them before any
  implementation change.

**Non-Goals:**
- Implementing the MAS build/signing/upload pipeline or `package-mas.sh`.
- Creating the App Store Connect record, provisioning profile, or any cert.
- Any server, relay, store-submission, or core change.
- Deciding (a)–(d) here — they are owner-owed.

## Decisions

### D1 — Amend, don't fork: re-scope the existing distribution requirement

MAS and the direct `.dmg` are two paths of the **same** capability
(`desktop-macos-runtime`). Writing a standalone "MAS build MUST be sandboxed"
requirement next to the existing "MUST NOT be sandboxed" would leave two
contradictory SHALLs in the promoted spec. **Decision:** MODIFY the
"Signed, notarized distribution" requirement so the no-sandbox clause is scoped
to the `.dmg` path, and ADD the MAS path under it, plus the sandbox entitlement
and sandbox-compatibility requirements. The requirement title (its test-id slug)
is preserved; only its body widens.

- *Base spec:* `desktop-macos` is archived and `desktop-macos-runtime` is promoted
  to `openspec/specs/`, so this delta's MODIFIED applies directly against the
  promoted "Signed, notarized distribution" requirement (verified: the titles
  match and `openspec validate --strict` passes).

### D2 — App Sandbox entitlement set: the minimum, and only the minimum

MAS requires `com.apple.security.app-sandbox`. The only capability the app needs
through the sandbox boundary is the **outbound** gRPC/relay stream, covered by
`com.apple.security.network.client` (already present). Everything else the app
does is inside its own container.

| Entitlement | MAS build | Why |
|---|---|---|
| `com.apple.security.app-sandbox` | **true** | MAS mandates it |
| `com.apple.security.network.client` | **true** | core's outbound engine stream to the gRPC server |
| `com.apple.security.network.server` | **absent** | debug-only (Flutter VM service); never in a shipped build |
| file-access (user-selected / downloads / etc.) | **absent** | core data lives in the container; no file pickers in v1 |
| camera / microphone | **absent** | desktop has no outbound video/media capture (desktop-macos D4) |
| `keychain-access-groups` | **open (b)** | not needed for the app's *own* default group; only for sharing. To confirm by spike, not assume |

**Decision (recommended, owner to confirm (b)):** sandbox on, `network.client`
on, nothing else.

### D3 — Sandbox impact on the login Keychain (OsKeychain)

Under the sandbox, generic-password Keychain items an app creates are scoped to
the app's **default keychain access group** (`$(AppIdentifierPrefix)<bundle-id>`),
and the app can read/write its own items without an explicit
`keychain-access-groups` entitlement — that entitlement is only for *sharing*
items across apps. `OsKeychain` (via `keyring`) stores under service `vyajena2`
and should keep working within the MAS build.

- *Must be confirmed by a spike, not assumed:* a full `Core.open` →
  `open_key_store()` → `OsKeychain` → `get_or_create` roundtrip under a
  **sandboxed, Apple-Distribution-signed** build (the `desktop-macos` spike ran
  ad-hoc-signed and non-sandboxed). On Apple Silicon the identity key may use the
  Secure Enclave; confirm the sandboxed entitlement set still permits the key op.
- *Consequence:* the MAS app's Keychain group differs from the `.dmg` build's, so
  the two installs do **not** share identity keys — see D5.

### D4 — Sandbox impact on the core data directory

`CoreDataDir.prepare()` calls `FileManager.url(for: .applicationSupportDirectory …)`.
Under the sandbox this returns the **container** path
(`~/Library/Containers/<bundle-id>/Data/Library/Application Support`), not the
shared `~/Library/Application Support`, and `create: true` makes it. The existing
`<bundle-id>/core` suffix then produces a redundant nested `<bundle-id>` inside
the container — **harmless** (still a valid, writable, backup-excluded path), so
no code change is strictly required; a later implementation change may drop the
now-redundant suffix for tidiness and update the comment (which currently asserts
"NOT sandboxed"). No file-access entitlement is needed: the container is the app's
own.

```mermaid
flowchart LR
  subgraph dmg[".dmg (Developer ID, no sandbox)"]
    A1[OsKeychain: login Keychain, no access group] 
    A2["~/Library/Application Support/&lt;bundle-id&gt;/core"]
  end
  subgraph mas["Mac App Store (sandboxed)"]
    B1["OsKeychain: login Keychain, app access group"]
    B2["~/Library/Containers/&lt;bundle-id&gt;/Data/.../core"]
  end
  A1 -. different access group .- B1
  A2 -. different container .- B2
```

### D5 — Install isolation: MAS is a separate device

Because the sandboxed MAS install has a different Keychain access group and a
different data container from the `.dmg` install, it sees **neither** the `.dmg`
build's keys **nor** its data. There is no in-place migration. A user with the
`.dmg` who installs the MAS build therefore **re-joins as a new secondary device**
through the existing device-add flow (desktop-macos D6) — no new crypto, no
server change; the server just sees an ordinary Add verified against the user's
pinned identity key. This is the key user-visible consequence the owner must
accept (open decision (d)), and it also shapes (a): "MAS **in addition to** the
`.dmg`" means two parallel identities per user, not one app with two downloads.

### D6 — Provisioning and delivery (mechanical once (c) is decided)

MAS needs, beyond the sandbox:

- an **App Store Connect app record** with a bundle id — reuse the iOS
  `com.purplechaamba.vyajena` (one record, possible universal purchase) or a
  distinct macOS id (open decision (c));
- a **Mac App Store provisioning profile** for that App ID;
- the **Apple Distribution** cert (team `XMVHK3YASX` already has it — unlike the
  missing *Developer ID Application* cert that blocks the `.dmg` path) plus a
  **Mac Installer Distribution** cert to sign the `.pkg`;
- a signed **`.pkg`** built with `productbuild` / Xcode and uploaded via
  Transporter or `xcrun altool`/`notarytool`-free App Store Connect upload.

None of this is built in this change.

## Risks / Trade-offs

- **Sandboxed Keychain not yet demonstrated.** The `desktop-macos` spike was
  ad-hoc-signed and unsandboxed; the sandboxed, Apple-Distribution-signed Keychain
  roundtrip (D3) is the one real unproven assumption. De-risk with a throwaway
  spike before any implementation change — mirror the `desktop-macos` Phase 0 spike
  under `spikes/mac-app-store/`.
- **Two parallel distributions = two identities (D5).** If the owner keeps both
  (a), support must explain that the MAS app and the `.dmg` app are separate
  devices of the same user. Picking MAS-only avoids the confusion but drops
  non-store users.
- **`network.client` and App Store review.** MAS review scrutinises entitlements
  vs. declared use; the minimal set (D2) is defensible, but the app must also pass
  App Store content/metadata review (privacy labels, export-compliance
  `ITSAppUsesNonExemptEncryption`) — an owner/submission concern tracked elsewhere,
  not specced here.
- **Deployment target.** MAS inherits the Xcode 27 floor already set by
  `desktop-macos` (12.0); no new constraint.

## Migration Plan

- Spec/design only; nothing to roll back. A later, owner-gated implementation
  change adds the MAS entitlements variant + `package-mas.sh` and leaves the `.dmg`
  path untouched (if (a) = "in addition to").

## Open Questions

Resolved 2026-12-07 (see proposal.md "Owner decisions"):

- (a) **Deferred** — MAS not pursued now; ship the notarized `.dmg` via a GitHub release.
- (b) Recorded (minimal set: `app-sandbox` + `network.client`); `keychain-access-groups` left to the spike. Not built.
- (c) **Resolved** — reuse the iOS bundle id `com.purplechaamba.vyajena` if/when MAS is revisited.
- (d) **Held** (moot while deferred) — MAS is a separate install/device; no `.dmg`→MAS migration.

Next step for the chosen path (separate, owner-gated follow-up, not here):
package the notarized `.dmg` into a GitHub release (+ site link).

## Spike results

- **None yet.** The sandboxed Apple-Distribution-signed Keychain roundtrip (D3) is
  the designated Phase 0 spike for the *implementation* change; it has not been run
  (this change is spec + exploration only). Record its result here when run.
