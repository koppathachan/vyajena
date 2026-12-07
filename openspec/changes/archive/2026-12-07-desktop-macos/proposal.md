## Why

vyajena2 runs only on iOS and Android, yet most of the hard part — the Rust
device core, MLS, the keystore, the persistent engine stream — is already
portable, and a desktop client slots into the existing multi-device model as
just another device with **no protocol change**. A macOS client is the fastest
path to a desktop vyajena2: it reuses the Apple signing we already have, gives
Keychain parity with iOS, and is the machine we develop on. This change is the
Phase 1 macOS MVP; Windows is deliberately a later, separate change because it
adds a new keystore-trust and signing axis.

This promotes the exploration in `exploration.md` (same directory) to a formal
change. It resolves four owner decisions (recorded there, answered 2026-12-05):
**Q1** ship to users (so macOS notarization is a v1 requirement, and a later
Windows change will owe a TPM/Hello keystore backend before any Windows *admin*
device); **Q2** distribute as a direct notarized `.dmg`; **Q3** receive media
fully but disable video *send* in v1; **Q4** onboard a desktop as a secondary
device from an existing device.

No `.proto` files change: desktop reuses the existing device-add and streaming
RPCs unchanged.

## What Changes

- Add a **macOS Flutter runner** (`app/macos`) and a **cargokit desktop build
  path** so Xcode/CMake builds `bridge/` for macOS. The Rust core (`client/`) is
  already cross-platform.
- Desktop **identity uses the existing `OsKeychain`** (keyring 4.2 → macOS
  Keychain) unchanged — no new cryptography, no keystore change.
- **Connection model:** the desktop holds the engine's persistent gRPC stream
  open and relies on the existing reconnect/catch-up. **No APNs/push path in
  v1** (deferred) — a real simplification over mobile's wake-and-sweep machinery.
- **Desktop shell:** adapt the mobile 3-tab layout to a **two-pane** (chat list +
  conversation) desktop layout, with **menu-bar/tray presence** and
  **launch-at-login**.
- **Media:** the desktop **receives everything fully** (images + MP4). **Video
  send is disabled/greyed** in v1 (no desktop ffmpeg transcode); photo-sticker
  cutout no-ops on desktop through the existing `SegmentationSource` seam.
- **Onboarding:** a desktop is added as a **secondary device from an existing
  device**, reusing the multi-device flow — no standalone bootstrap.
- **Distribution:** Developer ID + notarization (team `XMVHK3YASX`), a direct
  `.dmg`, **no App Sandbox**.

## Capabilities

### New Capabilities
- `desktop-macos-runtime`: the macOS build + packaging path (cargokit desktop,
  the `app/macos` runner, notarized `.dmg`), desktop identity via `OsKeychain`,
  the persistent-connection lifecycle (no push), onboarding a desktop as a
  secondary device, and the core-side gating of outbound video on desktop.
- `desktop-macos-shell`: the desktop UI and lifecycle — two-pane layout, window
  management, menu-bar/tray presence, launch-at-login, and the receive-all /
  video-send-disabled presentation.

### Modified Capabilities
<!-- None. Desktop is additive: app-ui (mobile) and client-runtime keep their
     existing requirements; this change adds desktop behavior in new capabilities
     rather than changing the mobile contract. -->

## Impact

- **New runner / build:** `app/macos/` (new), `app/rust_builder/` gains a desktop
  cargokit path alongside `android/` and `ios/`.
- **Reused unchanged:** `client/` core, `client/src/keystore/` (`OsKeychain`
  already routes `#[cfg(not(any(ios, android)))]`), `client/src/engine/`
  (persistent stream + catch-up), the device-add and streaming RPCs in
  `proto/vyajena/v1/` (no change), the server (no change).
- **Adapted:** `app/lib/` UI shell (mobile 3-tab → desktop two-pane), reusing the
  same `CoreService` door to the bridge.
- **Gated off in v1:** desktop outbound video transcode; photo-sticker cutout.
- **Build infra:** the shared external-disk cargo target now also builds desktop
  → builds stay serialized (existing constraint).
- **Signing/release:** macOS Developer ID + notarization pipeline (team
  `XMVHK3YASX`); a new `.dmg` packaging step.
