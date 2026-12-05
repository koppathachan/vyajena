## Context

vyajena2 ships only on iOS and Android, but the device core (`client/`), MLS,
the keystore seam, and the engine's persistent stream are already
cross-platform. A desktop client is device N+1 in the existing multi-device
model — no protocol change. This change is the **Phase 1 macOS MVP**. The
pre-proposal investigation is in `exploration.md` (same directory); this design
carries its findings forward and records the four owner decisions it resolved.

Current state, grounded in code:

- `client/src/keystore/mod.rs` → `open_key_store()` already routes
  `#[cfg(not(any(ios, android)))]` to `OsKeychain` (keyring 4.2 → macOS
  Keychain). Desktop identity needs no new backend.
- `client/src/engine/` already owns a persistent gRPC stream with
  reconnect/catch-up (re-ping on close + sweep).
- Multi-device (`your-devices`, `device-logout`, `replace-user`) already treats a
  user as N independent devices added from one another.
- Missing: an `app/macos` runner and a cargokit **desktop** build path
  (`app/rust_builder/` has only `android/` and `ios/`); a desktop UI shell.

Owner (Akhil) answered four decisions on 2026-12-05 (see `exploration.md` →
"Owner decisions"): **Q1** ship to users, **Q2** notarized `.dmg`, **Q3**
receive-only media (video send off), **Q4** secondary-device onboarding.

## Goals / Non-Goals

**Goals:**
- A runnable, signed, notarized macOS client that is a secondary device of an
  existing user, using the current core and server unchanged.
- Reuse `OsKeychain`, the engine stream + catch-up, and the device-add flow with
  no new cryptography and no `.proto` change.
- A two-pane desktop shell with menu-bar presence and launch-at-login.

**Non-Goals:**
- Windows (a later, separate change — it carries the TPM/Hello keystore axis).
- Any push/APNs wake-from-quit on macOS (persistent connection only in v1).
- Outbound video send / transcode on desktop; photo-sticker cutout on desktop.
- A standalone desktop bootstrap/invite flow.
- Any change to the server, the relay, or the wire contract.

## Decisions

### D1 — Desktop identity: `OsKeychain` unchanged (macOS bar already met)

The identity key signs device certificates; on an admin device, key loss is
permanent lockout, so at-rest protection matters. macOS, through `keyring`, uses
the login Keychain (Secure Enclave for key ops on Apple Silicon, login-gated) —
this already meets the mobile bar. **Decision:** macOS v1 uses `OsKeychain` as
is; no new keystore code.

- *Alternative considered:* a macOS-specific Secure Enclave backend. Rejected for
  v1 — `keyring`'s login-Keychain storage is sufficient and already wired.
- *Q1 (ship to users) consequence, deferred to the Windows change:* Windows'
  Credential Manager is DPAPI (software, per-user), which is **not** sufficient
  for a shipped Windows *admin* device — that change will owe a TPM / Windows
  Hello backend (`keystore/windows_tpm.rs`). Out of scope here.
- *Spike confirmed (2026-12-05):* on macOS `open_key_store()` resolves to
  `OsKeychain` and a full `Core.open` → `get_or_create` roundtrip (identity,
  device-auth, MLS signature, storage, session-token keys) read/wrote the login
  Keychain under service `vyajena2` with no key file on disk. See "Spike results".

### D2 — Connection model: persistent stream, no push

A desktop runs persistently (menu bar, launch-at-login) and can hold the engine
stream open, reusing the existing reconnect + sweep instead of mobile's
FCM/APNs wake machinery. **Decision:** macOS v1 holds the stream open and
catches up on reconnect; no APNs, no new server push path.

```mermaid
flowchart LR
  subgraph mobile
    K[app killed] -->|FCM/APNs wake| R1[reconnect] --> S1[sweep] --> C1[caught up]
  end
  subgraph desktop_v1
    T[menu-bar, always running] -->|persistent stream| L[live]
    L -.net drop.-> R2[reconnect] --> S2[sweep] --> L
  end
```

- *Alternative considered:* APNs-for-Mac wake-from-fully-quit. Deferred to a
  later phase — unnecessary while the app stays resident.

### D3 — Shell: two-pane, menu-bar presence, launch-at-login

The mobile 3-tab shell is phone-shaped. **Decision:** adapt it to a two-pane
(list + conversation) desktop layout over the same `CoreService` door, add a
menu-bar/tray presence and launch-at-login. This is the bulk of the net-new
work and where most of Phase 1's effort goes.

### D4 — Media: receive all, video send off (Q3)

Video transcode and photo-sticker segmentation are native iOS/Android plugins
with no desktop equivalent in v1. **Decision:** desktop receives and renders all
media (images + MP4); the outbound video path is withheld in both the UI and the
core; the existing `SegmentationSource` seam no-ops sticker cutout on desktop.

- *Alternative considered:* an ffmpeg desktop transcode path. Deferred to Phase 3
  — a new media dependency to package, sign and notarize, not worth v1.

### D5 — Packaging/signing: Developer ID + notarization, `.dmg`, no sandbox (Q2)

**Decision:** sign with Developer ID (team `XMVHK3YASX`), notarize, ship a direct
`.dmg`, and do **not** use the App Sandbox. Stable code-signing makes the
Keychain permission dialog stick across rebuilds (ties to D1). Because the client
ships to users (Q1), notarization is a v1 requirement, not a later nicety.

- *Alternative considered:* Mac App Store. Rejected for v1 — App Sandbox changes
  the Keychain/entitlement story and adds review friction.
- *Spike confirmed (2026-12-05):* the generated runner ships App-Sandbox
  entitlements by default; the spike removed them (no sandbox, per this
  decision). **Owner blocker:** no *Developer ID Application* certificate is
  installed on this machine (only *Apple Development* (HGCZV668KA) and *Apple
  Distribution* (XMVHK3YASX)). Developer ID signing + notarization (task 7.1/7.2)
  cannot be completed until the owner creates the Developer ID Application cert
  in the Apple Developer portal (team `XMVHK3YASX`) and provisions a notarytool
  credential. See "Spike results".

### D6 — Onboarding: secondary device only (Q4)

**Decision:** a macOS device joins only as a secondary device added from an
existing enrolled device, via the current device-add flow; it never
self-bootstraps. No new crypto, no new server path.

```mermaid
sequenceDiagram
  participant Phone as Alice's phone (enrolled)
  participant Server
  participant Mac as Alice's macOS device
  Mac->>Server: connect, present device key (awaiting add)
  Phone->>Server: Add commit for Mac's leaf (phone authors)
  Server->>Mac: Welcome + commit
  Note over Server,Mac: server & member clients verify Add<br/>against Alice's pinned identity key
  Mac->>Server: streaming; sweep catches up history-forward
```

## Risks / Trade-offs

- **cargokit desktop support is the main unproven integration** → de-risk with a
  Phase 0 throwaway spike (`spikes/desktop-macos/`) before Phase 1 implementation;
  record the result under this decision.
- **Keychain permission dialog under unsigned/dev builds** (the caveat in
  `keystore/mod.rs`) → sign early in the spike so the prompt is stable.
- **A desktop acting as an admin device** inherits the lockout stakes → keep
  admin identity on hardware-backed platforms; this is reinforced by the Windows
  bar deferred in D1.
- **Shared external-disk cargo target now also builds desktop** → keep builds
  serialized (existing project constraint).
- **No history backfill for a newly-added device** is an existing multi-device
  property, not introduced here; a fresh desktop sees messages from when it
  joined forward. Flag only; out of scope for this change.

## Migration Plan

- Additive: new `app/macos` runner + desktop cargokit path; no change to mobile,
  server, relay or proto. Nothing to roll back on the server side.
- Rollback = do not ship the `.dmg`; mobile and server are untouched.

## Open Questions

- None blocking Phase 1. Windows keystore (TPM/Hello) and APNs-for-Mac
  wake-from-quit are deferred to later changes, not open decisions for this one.

## Spike results

- **Phase 0 spike (cargokit + macOS runner + `OsKeychain`): PASS (2026-12-05).**

  Ran in the git-ignored `spikes/desktop-macos/` (throwaway, since deleted):
  a `flutter create --platforms=macos .` runner plus a desktop cargokit path
  (`rust_builder/macos/bridge.podspec` mirroring `ios/`, with
  `macos: ffiPlugin: true`) pointing at the real `bridge/` crate. The runner's
  `main()` called `RustLib.init()` then `Core.open(dataDir)` and printed a
  PASS/FAIL line so it could be verified headlessly.

  Confirmed:
  - **cargokit desktop build works (D-risk retired).** `flutter build macos`
    drove cargokit's existing, already-Darwin-aware `build_pod.sh`
    (`CARGOKIT_DARWIN_PLATFORM_NAME=macosx`) to compile `bridge/` for the
    host target and emit `libbridge.a`, which the podspec force-loads into the
    runner. No platform-specific source change to `client/` or `bridge/` was
    needed. The one real fix: the generated runner/Podfile set
    `MACOSX_DEPLOYMENT_TARGET = 10.15`, below Xcode 27's floor of 12.0 — bump to
    `12.0` in the podspec, `Podfile` (incl. a `post_install` override of
    `flutter_additional_macos_build_settings`), and the Runner project. Carry
    this into the real `app/macos` + `app/rust_builder/macos` in Phase 1.
  - **Runner launches + initializes the core over frb (task 1.2).**
    `RustLib.init()` loaded the statically-linked symbols (frb's default
    `stem: 'bridge'` loader, no Dart loader change) and `Core.open` returned a
    live `CoreImpl` — process exited 0.
  - **`OsKeychain` read/write works (task 1.3).** `Core.open` →
    `open_key_store()` → `OsKeychain` → `get_or_create` wrote and read the five
    device secrets in the login Keychain (service `vyajena2`, profile `app`),
    no key file on disk.

  Caveats / not fully exercised here:
  - The verified run was **ad-hoc** signed (`flutter build` default). The
    "prompt stays stable across rebuilds" property was **not** re-demonstrated
    under a stable identity in the spike: doing so would delete the login
    Keychain items the spike created and re-sign the bundle, both of which this
    environment blocked as destructive. It is a documented macOS property — the
    Keychain ACL matches on the code signature's designated requirement, so a
    stable identity (Apple Development, or Developer ID in release) keeps the
    item accessible across rebuilds while ad-hoc/unsigned does not — and is
    exactly why D5 forbids the App Sandbox and requires stable signing.
  - **Developer ID + notarization (tasks 7.1/7.2) are owner-blocked:** no
    *Developer ID Application* certificate is installed (see D5). Everything
    else (groups 2–6, 8) is unblocked.

  Side effect to clean up: the spike wrote real key items to the login Keychain
  under service `vyajena2`, accounts `app/{identity-key,device-auth-key,
  mls-signature-key,storage-key,session-token}`. A future real macOS app uses
  the same service+profile, so these should be deleted (owner, or on approval):
  `security delete-generic-password -s vyajena2 -a app/<name>` for each.
