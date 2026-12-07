# Exploration: vyajena2 on the desktop (mac-first)

Status: **exploration / pre-proposal** (not a formal change yet — no specs/tasks).
Drafted 2026-12-05; owner decisions Q1–Q4 answered 2026-12-05 (see "Owner
decisions" below). Goal: pin the two decisions that gate a real proposal — the
**keystore bar** and the **connection model** — and lay out a mac-first phasing.

---

## Why

vyajena2 is iOS + Android only today. A desktop client (macOS first, Windows
second) is attractive because most of the hard part is already portable, and a
desktop device slots into the existing multi-device model with **no protocol
change**.

This doc is deliberately mac-first: macOS reuses the Apple signing we already
have, gives Keychain parity with iOS, and is the machine we develop on — so it is
the fastest path to a client we can actually run. Windows is scoped as a
follow-on because it adds a genuinely new axis (keystore trust + separate signing
+ a Windows test box).

---

## What's already done (the head start)

```
                       vyajena2 stack — desktop readiness
   ┌──────────────────────────────────────────────────────────────────┐
   │ app/        Flutter UI (iOS+Android)      ✗ no macos/windows runner │
   │ bridge/     flutter_rust_bridge glue      ~ builds via cargokit      │
   │ rust_builder/ cargokit                    ✗ only android/ + ios/      │
   │ client/     Rust device core              ✓ cross-platform            │
   │   keystore/ OsKeychain (keyring 4.2)      ✓ macOS/Windows/Linux        │
   │   engine/   owns the gRPC connection      ✓ persistent stream today    │
   │ server/     one Pi gRPC server            ✓ unchanged                  │
   └──────────────────────────────────────────────────────────────────┘
```

Concretely, grounded in the code:

- **The keystore seam already targets the desktop.** `client/src/keystore/mod.rs`
  → `open_key_store()` routes `#[cfg(not(any(ios, android)))]` to
  `OsKeychain::probe()`, which uses `keyring = "4.2"` and so already speaks
  **macOS Keychain, Windows Credential Manager, Linux Secret Service**.
  `KeyStoreKind::OsKeychain` is already a modeled "desktop" kind. There is a
  `FileKeyStore` 0600 fallback (Unix-only) behind an explicit opt-in.
  → *The keystore is not the big unknown I first assumed; for macOS it is
  essentially already there.*
- **A desktop is just device N+1.** The multi-device work already merged
  (`your-devices`, `device-logout`, own-device presence, `replace-user`) treats a
  user as N independent devices. A desktop client is a new device added like any
  other — **no new cryptography, no invariant change.**
- **The engine already holds a persistent stream** with reconnect/catch-up
  (re-ping on stream close + sweep), which is exactly what a desktop app wants.

What is **not** there yet:

- No `app/macos` (or `windows`/`linux`) Flutter runner — needs `flutter create
  --platforms=macos .`.
- `app/rust_builder/` (cargokit) has only `android/` and `ios/` — needs a desktop
  build path so Xcode/CMake builds `bridge/`.
- Desktop UI (the mobile 3-tab shell is phone-shaped).

---

## The two decisions to pin

### D1 — The keystore bar

The identity key signs device certificates; on an **admin** device, key loss is a
permanent lockout. So "how well are keys protected at rest" matters, and it
differs by platform:

```
             at-rest protection of the identity key
   iOS/Android   ████████████  hardware-backed (Secure Enclave / Keystore)
   macOS         ███████████   login Keychain via keyring (Secure Enclave on
                               Apple Silicon for key ops; login-gated)
   Windows       ██████        Credential Manager = DPAPI (software, per-user;
                               decryptable by any code running as that user)
   File (0600)   ███           opt-in fallback, Unix-only
```

- **macOS: the bar is already met.** Use `OsKeychain` as-is. The only real work
  is UX: `keystore/mod.rs` notes a rebuilt binary waits on the keychain permission
  dialog — **stable code-signing makes that prompt stick**, so this ties to D5.
- **Windows (Phase 2): bar now DECIDED (Q1 = ship to users).** `keyring` →
  Credential Manager is DPAPI-backed (software, per-user). Because the desktop
  ships to users, a Windows device that holds an **admin** identity must use a
  **TPM / Windows Hello-backed backend** (`keystore/windows_tpm.rs`, new work) —
  bare Credential Manager is accepted only for **non-admin** Windows devices. The
  `FileKeyStore` fallback is *not* a Windows answer (it is Unix-only).

**Pin for the proposal:** macOS v1 uses `OsKeychain` unchanged. Windows ships
only once `windows_tpm.rs` exists for admin devices; Credential Manager covers
non-admin Windows devices in the meantime.

### D2 — Connection model: persistent stream, drop push

Mobile leans on FCM/APNs to wake the app and a catch-up machinery to recover
missed pushes. A desktop app runs persistently (menu-bar/tray, launch-at-login)
and can simply **hold the engine's gRPC stream open and reconnect** — reusing the
catch-up that already exists.

```
   mobile:   [app killed] --FCM/APNs wake--> [reconnect] --sweep--> catch up
   desktop:  [tray, always running] ---- persistent stream ----> live
             (optional later: APNs-for-Mac / WNS wake-from-quit)
```

**Pin for the proposal:** macOS v1 = **persistent connection, no APNs, no new
server push path.** Wake-from-fully-quit (APNs/WNS) is a later nicety, not v1.
This is a real simplification — desktop sidesteps the hardest mobile reliability
work.

---

## Secondary decisions (flag now, resolve in the proposal)

- **D3 — Shell / lifecycle.** Desktop wants a sidebar + detail (list and
  conversation side-by-side), window management, menu-bar/tray presence,
  launch-at-login, keyboard shortcuts. The mobile 3-tab shell (`app-shell`)
  adapts to a two-pane layout. **This is the bulk of the net-new work.**
- **D4 — Native-media fallback (RESOLVED, Q3).** Video transcode and
  photo-sticker segmentation are native iOS/Android plugins. Desktop v1:
  **receive** everything fully (images + MP4); **video send is disabled/greyed**
  (ffmpeg path deferred to Phase 3); sticker cutout has no desktop equivalent —
  the existing pluggable `SegmentationSource` seam already lets it no-op on
  desktop.
- **D5 — Packaging / signing (RESOLVED, Q2).** macOS: **Developer ID +
  notarization** (team `XMVHK3YASX`) for a direct `.dmg`, **no App Sandbox**.
  Ties back to D1's keychain-prompt UX (stable signing makes the prompt stick).
  Windows (Phase 2): code-signing cert (Microsoft Store not chosen).

---

## Mac-first phasing

```
  Phase 0  SPIKE (throwaway, spikes/desktop-macos/)
           • flutter create --platforms=macos; cargokit builds bridge/ for macOS
           • prove a macOS runner launches the core + OsKeychain works signed
           → record result in the proposal's design.md, delete the spike

  Phase 1  macOS MVP  ← the formal proposal
           • two-pane desktop shell, tray + launch-at-login
           • persistent connection (D2), OsKeychain identity (D1)
           • secondary-device onboarding from the phone (Q4)
           • receive everything; text + image send; video/sticker send gated (D4)
           • distribution: notarized .dmg, Developer ID, no sandbox (D5/Q2)

  Phase 2  Windows  (separate proposal)
           • admin devices require TPM/Hello backend — windows_tpm.rs (D1/Q1);
             Credential Manager OK for non-admin only
           • persistent connection (or WNS), code signing, Windows test device

  Phase 3  Desktop niceties
           • APNs/WNS wake-from-quit, ffmpeg media, richer shortcuts
```

---

## Owner decisions (answered 2026-12-05)

These four gated the proposal; all are now resolved.

- **Q1 — audience: SHIP TO USERS.** The desktop client is for the user base, not
  only the owner's own devices. Two hard consequences:
  - **Windows keystore bar is now pinned high (D1).** Before any Windows device
    may hold an **admin** identity, Windows needs a TPM / Windows Hello-backed
    backend (`keystore/windows_tpm.rs`) — bare Credential Manager/DPAPI is *not*
    enough for a shipped admin device. Non-admin Windows devices may use
    Credential Manager.
  - **macOS signing + notarization is a v1 requirement**, not a later nicety —
    an unsigned/dev build is not shippable (ties to D5).
- **Q2 — macOS distribution: direct notarized `.dmg`.** Developer ID +
  notarization (team `XMVHK3YASX`), **no App Sandbox**. Simplest entitlement
  story, and the stable code-signing that makes the keychain permission prompt
  stick (D1/D5).
- **Q3 — desktop video send: RECEIVE-ONLY in v1.** Desktop receives all media
  (images + MP4) fully; outbound video transcode is disabled/greyed in the UI.
  No desktop ffmpeg path in Phase 1 — deferred to Phase 3 (D4).
- **Q4 — onboarding: SECONDARY DEVICE from an existing one.** A desktop is added
  like any other device from the phone/an existing device. Reuses the
  multi-device model — **no new crypto, no new server path, no standalone
  bootstrap flow.**

Net effect on scope: macOS Phase 1 is unchanged by these answers (it was already
notarized-.dmg, receive-only media, secondary-device onboarding). The one thing
that *grew* is **Windows (Phase 2)**: "ship to users" turns the Windows keystore
from an open question into committed TPM/Hello work before a Windows admin device
can exist.

---

## Risks / watch-items

- macOS keychain permission-dialog UX under **unsigned/dev** builds (the exact
  caveat in `keystore/mod.rs`) — sign early in the spike.
- A desktop acting as an **admin** device inherits the lockout stakes; keep admin
  identity on hardware-backed platforms until D1's Windows bar is resolved.
- The shared external-disk cargo target now also builds desktop → keep builds
  serialized (existing constraint).
- cargokit desktop support is the main unproven integration — Phase 0 de-risks it.

---

## Bottom line

The core is already portable and the keystore already targets desktop keychains,
so **macOS is close**: the real work is the desktop shell (D3) and build
scaffolding, with the connection model simplified to a persistent stream (D2).
macOS v1 needs **no new crypto, no new server path, and no keystore change**.
Windows is a deliberate Phase 2 because of the keystore-trust and signing axis —
and "ship to users" (Q1) now commits Windows to a TPM/Hello backend before any
Windows admin device. **Q1–Q4 are resolved**; next is the Phase 0 spike, then
promote Phase 1 to a formal `/opsx:propose`.
