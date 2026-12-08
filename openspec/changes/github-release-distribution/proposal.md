## Why

The server already publishes a GitHub Release on every `server-v*` tag (binaries + `SHA256SUMS`), but the app has no equivalent: `release-app.yml` only pushes the Android App Bundle to Play internal and the iOS IPA to TestFlight. There is no public, direct download — which matters most for macOS, whose app has no store path at all and is meant to ship as a notarized `.dmg` (capability `desktop-macos-runtime`). Today that `.dmg` is a manual local build, and it is currently blocked on a Flutter 3.44.4 × Xcode 27.2 `lipo` incompatibility; moving it into CI both unblocks it and closes the app/server asymmetry.

## What Changes

- On an `app-v<x.y.z>+<build>` tag, after the store uploads, CI creates a **GitHub Release** carrying direct-download artifacts and a `SHA256SUMS` file, mirroring `release-server.yml`.
- The release carries the macOS **notarized, stapled `.dmg`** (built, Developer ID signed and notarized in CI via `deploy/desktop/package-macos.sh`).
- The release carries a **sideloadable Android `.apk`** (a universal `flutter build apk --release`) alongside the existing AAB→Play path.
- **iOS is explicitly excluded** from the GitHub Release: an IPA is not installable without ad-hoc/enterprise provisioning, so iOS stays store-only (TestFlight/App Store).
- The GitHub Release composes with the existing owner-approved `release` environment gate; the release is staged so the owner controls when it goes public (draft-vs-published is an open decision below).

## Capabilities

### New Capabilities
- `app-distribution`: how the app's release artifacts are produced and delivered to users — the mapping of each platform to a channel (Android→Play, iOS→TestFlight/App Store, macOS→direct `.dmg`), and the new CI-published GitHub Release channel that carries the macOS `.dmg` and a sideloadable Android APK with `SHA256SUMS`, triggered on `app-v*` tags. Owns the artifact-integrity and channel-exclusion requirements; does not re-specify the internal store-upload mechanics.

### Modified Capabilities
- `desktop-macos-runtime`: the "Signed, notarized distribution" requirement gains that the `.dmg` is produced in CI and delivered through a GitHub Release (not only "a `.dmg`"), and records the target architecture decision (arm64 vs universal).

## Impact

- `.github/workflows/release-app.yml`: a new macOS packaging job (runs `deploy/desktop/package-macos.sh`), an APK build step, and a final `gh release create` job that gathers the `.dmg` + `.apk` + `SHA256SUMS`.
- `.github/scripts/`: a helper for the APK build/sign and for assembling the release (parallel to `android-aab.sh`, `play-upload.sh`).
- `deploy/desktop/package-macos.sh`: invoked by CI (may need an arch flag / Xcode-version pin; see design).
- CI runners/secrets: either the self-hosted `xcode-27` Mac runner (owner's keychain identity + notary profile, no new secrets) or imported GitHub Actions secrets — an owner decision (design).
- No `.proto` files change; no wire-contract impact. No application or core logic changes. Invariants (keys, content, commit authority, push minimalism) are untouched.

**Open decisions for the owner** (carried into `design.md`, not decided here):
1. **macOS build host & secrets** — self-hosted `xcode-27` runner (reuses the owner's keychain Developer ID cert for team `XMVHK3YASX` + the `vyajena-notary` profile, no new GitHub secrets) vs a runner with the cert/notary creds imported as GitHub Actions secrets; and the **architecture** (arm64-only, matching current intent, vs universal arm64+x86_64 which needs the `lipo`/Xcode-version issue resolved).
2. **Android APK signing identity** — CI signs the AAB with the *upload* key, but Play re-signs with the *app-signing* key, so an upload-key APK would not share Play's signature (no cross-channel update). Choose: a dedicated distribution key, obtaining Play's app-signing certificate, or accepting separate installs.
3. **Release mechanics** — GitHub Release as a draft for the owner to publish vs auto-published; release-notes source.

These are policy/key decisions owned by Akhil; design D3 ("no key, certificate or profile is tracked by git") still holds — any signing material lives in GitHub Actions secrets or the runner keychain, never in the repo.
