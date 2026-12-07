## 1. Phase 0 spike (throwaway, de-risk cargokit)

- [x] 1.1 In `spikes/desktop-macos/` run `flutter create --platforms=macos .` and wire a desktop cargokit path so `bridge/` builds for the macOS host target
- [x] 1.2 Prove the macOS runner launches and initializes the Rust core over flutter_rust_bridge
- [x] 1.3 Prove `OsKeychain` reads/writes the login Keychain (roundtrip PASS; verified under an ad-hoc signed build. Developer-ID signing + the "stable across rebuilds" re-demonstration are owner-blocked — no Developer ID cert — see design.md "Spike results")
- [x] 1.4 Record the spike result under D1/D5 and the "Spike results" section of design.md, then delete the spike

## 2. macOS build scaffolding

- [x] 2.1 Add the real `app/macos` Flutter runner to the app
- [x] 2.2 Add the desktop cargokit build path in `app/rust_builder/` alongside `android/` and `ios/`
- [x] 2.3 Confirm `flutter build macos` compiles `bridge/` and produces a launchable app bundle (spec: desktop-macos-runtime/macos-build-path) — built `vyajena.app` (debug), cargokit emitted `libbridge.a`, all plugins compiled for macOS

## 3. Desktop identity and connection

- [x] 3.1 Confirm `open_key_store()` resolves to `OsKeychain` on macOS and no key file is written without opt-in (spec: desktop-macos-runtime/desktop-identity-lives-in-the-macos-keychain) — `client/tests/key_storage.rs` (macOS-gated) asserts `open_key_store()` → `OsKeychain` via `probe` (prompt-free)
- [x] 3.2 Hold the engine stream open for the desktop lifecycle; verify reconnect + sweep recovers messages missed during a network drop, with no push path (spec: desktop-macos-runtime/persistent-connection-without-push) — `bridge/tests/desktop_macos.rs::reconnect_sweeps_messages_missed_while_offline` (stop → peer sends → start → sweep catches up in order)

## 4. Secondary-device onboarding

- [x] 4.1 Wire the desktop onboarding UI to join only via the existing device-add flow from an enrolled device (spec: desktop-macos-runtime/desktop-joins-only-as-a-secondary-device) — `onboarding_screen.dart` shows a link-only `_buildDesktop` on macOS (no invite/`register` path); the link flow reuses `LinkThisDeviceScreen`
- [x] 4.2 Ensure the desktop never self-bootstraps when no device of its user is enrolled (spec: desktop-macos-runtime/desktop-joins-only-as-a-secondary-device) — `bridge/tests/desktop_macos.rs::a_macos_device_joins_only_as_a_secondary_device` asserts a fresh desktop has no identity and joins only via link_request → approve_link → complete_link

## 5. Desktop shell (UI)

- [x] 5.1 Build the two-pane (list + conversation) layout over the existing `CoreService` door (spec: desktop-macos-shell/two-pane-desktop-layout) — `shell/desktop_shell.dart` (rail + list + detail pane) via `onOpenChat`; `group_gate.dart` picks it on macOS; `test/shell/desktop_shell_test.dart` covers the two-pane behavior
- [x] 5.2 Add menu-bar/tray presence and a launch-at-login toggle so the connection stays live with the window closed (spec: desktop-macos-shell/menu-bar-presence-and-launch-at-login) — `AppDelegate.swift` adds an `NSStatusItem` (Open/Quit) and returns false from `applicationShouldTerminateAfterLastWindowClosed`; `MainFlutterWindow.swift` sets `isReleasedWhenClosed = false` (engine survives a closed window) and serves a `vyajena/desktop` channel for launch-at-login via `SMAppService` (macOS 13+); `profile_screen.dart` shows the toggle on macOS over `DesktopSettings` (disabled on < 13); compiles via `flutter build macos`
- [x] 5.3 Verify the desktop UI opens no network connection and persists/logs no plaintext (spec: desktop-macos-shell/desktop-ui-preserves-the-view-only-invariant) — `DesktopShell`/`ProfileScreen` reach the core only through `CoreService`, reusing the same screens as mobile; no Dart networking or plaintext persistence is added (widget tests drive it entirely through the fake core)

## 6. Media gating

- [x] 6.1 Withhold the outbound video path in the core/bridge for the desktop target (spec: desktop-macos-runtime/no-outbound-video-on-desktop-in-v1) — runtime `Core.set_desktop` flag gates `send_video` with `CoreError::VideoUnsupported`; `bridge/tests/desktop_macos.rs::desktop_withholds_video_send_but_still_receives_and_plays_video` (refuses send, nothing uploaded, still downloads/plays received video, text still sends)
- [x] 6.2 Hide/disable the video-send affordance in the desktop composer while keeping text + image send; render received video (spec: desktop-macos-shell/video-send-affordance-withheld-on-desktop) — `chat_screen.dart` passes `pickVideos: null` on macOS so the Video entry is absent; photo/text stay; `test/shell/desktop_shell_test.dart` asserts no `attach-video`
- [x] 6.3 Confirm the `SegmentationSource` seam no-ops photo-sticker cutout on desktop — `chat_screen.dart` passes `segmenter: null` on macOS (no `attach-sticker`); the native segmentation seam is iOS/Android-only, so there is no desktop cutout path (test asserts the sticker entry is absent)

## 7. Packaging and signing

- [x] 7.1 Add a macOS release step: Developer ID signing (team `XMVHK3YASX`), no App Sandbox — `deploy/desktop/package-macos.sh` (shellcheck-clean) does release build → Developer ID codesign (hardened runtime, `Release.entitlements`, no sandbox); `Release.entitlements` has no App Sandbox key
- [ ] 7.2 Notarize and staple, package a `.dmg`; verify `stapler validate` passes (spec: desktop-macos-runtime/signed-notarized-distribution) — the script's dmg + notarytool + stapler steps are written, but running them is OWNER-BLOCKED: no "Developer ID Application" certificate exists for team `XMVHK3YASX` (only Apple Development/Distribution). Owner creates the cert + a notarytool keychain profile, then runs `deploy/desktop/package-macos.sh`

## 8. Tests and validation

- [x] 8.1 Add tests in the crate `tests/` folders naming the runtime requirements (identity, persistent-connection, secondary-device onboarding, video-send-off) — `client/tests/key_storage.rs` (identity → OsKeychain), `bridge/tests/desktop_macos.rs` (secondary-device join, reconnect sweep, video-send-off), plus `app/test/shell/desktop_shell_test.dart` for the shell UI (two-pane, video affordance withheld, launch-at-login)
- [x] 8.2 `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`, and `cd app && flutter analyze` clean for the macOS target — Rust validation run (fmt + the new tests + clippy -D warnings) exited 0; `flutter analyze` reports no issues; full `flutter test` passes (400 tests); `flutter build macos` succeeds
- [x] 8.3 `openspec validate desktop-macos --strict` passes
