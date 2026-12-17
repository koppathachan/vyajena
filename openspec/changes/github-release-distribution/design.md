## Context

`release-server.yml` ends each `server-v*` build with `gh release create <tag> vyajena-server rathole SHA256SUMS`, giving the server a durable, verifiable download. `release-app.yml` has no such step: its `android → Play internal` job uploads an AAB via `android-aab.sh`/`play-upload.sh`, and its `ios → TestFlight` job uploads an IPA — both behind the owner-approved `release` environment. Nothing produces a public app download.

This gap is sharpest for macOS: capability `desktop-macos-runtime` ("Signed, notarized distribution") says release builds are Developer ID signed, notarized and shipped as a `.dmg`, but no CI produces it — it is a manual local run of `deploy/desktop/package-macos.sh`, currently blocked by a Flutter 3.44.4 × Xcode 27.2 `lipo -verify_arch` incompatibility (multi-arch verify rejected). Android has an AAB (Play-only, not sideloadable) but no APK a user can download.

This change adds a GitHub Release channel to `release-app.yml` carrying the macOS `.dmg` and a sideloadable Android APK, with `SHA256SUMS`, triggered on `app-v*` tags. It is CI/distribution plumbing: no app, core, wire or server changes, and no invariant is touched.

## Goals / Non-Goals

**Goals:**
- A GitHub Release per `app-v*` tag carrying the notarized macOS `.dmg`, a universal Android `.apk`, and `SHA256SUMS`.
- Produce the `.dmg` in CI (unblocking the manual/local toolchain problem) via `deploy/desktop/package-macos.sh`.
- Keep the signing material out of the repo (design D3) and under the owner's control.

**Non-Goals:**
- iOS direct download — an IPA needs ad-hoc/enterprise provisioning; iOS stays store-only.
- Re-specifying or changing the existing store-upload mechanics (AAB→Play, IPA→TestFlight).
- Auto-merge/auto-publish policy, a landing/download website, auto-update inside the apps, or Sparkle/appcast — later, separate.
- Any change to keys, content handling, commit authority, or the wire contract.

## Decisions

### D1 — Mirror the server's GitHub-Release pattern, gated by `release`
Add a final `release` job to `release-app.yml` that runs after the platform jobs, gathers their artifacts, writes `SHA256SUMS`, and calls `gh release create` — exactly as `release-server.yml` does. It sits behind the same owner-approved `release` environment, so no artifact is published without the owner. *Alternative (separate workflow on the same tag):* rejected — two workflows racing one tag complicates the environment gate and artifact hand-off.

```mermaid
flowchart TD
  tag["push tag app-v1.x.y+n"] --> guard[guard: release-guard.sh]
  guard --> and[android → Play internal]
  guard --> ios[ios → TestFlight]
  guard --> mac[macos → .dmg build+notarize]
  and -. upload-artifact app.apk .-> rel
  mac -. upload-artifact vyajena.dmg .-> rel
  rel["release: SHA256SUMS + gh release create (draft)"]
  ios --> storeOnly["(no GitHub asset — store only)"]
```

### D2 — Build the `.dmg` on a runner with imported signing secrets
**Decided (owner): imported GitHub Actions secrets**, not the self-hosted runner — the Developer ID `.p12` (+ password) and notary credentials are stored as encrypted CI secrets and imported into a temporary keychain for the build, so the macOS job does not depend on the self-hosted `xcode-27` Mac being online. The signing material stays out of the repo (design D3); it lives only in GitHub Actions secrets and is never logged.

For reference, the rejected alternative: the `ios → TestFlight` job already runs on `runs-on: xcode-27`, a self-hosted Mac whose keychain holds the owner's `Developer ID Application (XMVHK3YASX)` identity and the `vyajena-notary` notarytool profile. Running `package-macos.sh` there reuses them by name — **no cert or notary secret enters GitHub**, best fit for design D3. *Alternative (hosted ubuntu/macos runner + imported secrets):* rejected unless the self-hosted runner is unavailable; it would require exporting the Developer ID private key (`.p12` + password) and notary credentials into GitHub Actions secrets. **Open:** whether the `xcode-27` runner is the same Mac that hit the local `lipo` bug (see D3/Risks).

### D3 — Target architecture: arm64-only for v1
**Decided (owner): arm64-only.** `package-macos.sh`'s default universal build triggers Flutter 3.44.4's `lipo <bin> -verify_arch arm64 x86_64`, which Xcode 27.2's `lipo` rejects ("requires exactly one input file"); single-arch verify succeeds. An arm64-only build (`FLUTTER_XCODE_ARCHS=arm64`) both sidesteps the bug and matches the stated intent of an Apple-Silicon `.dmg`. *Alternatives:* universal arm64+x86_64 (needs the toolchain resolved — pin a compatible Xcode on the runner, or bump Flutter past the per-arch-verify fix; CI pins 3.44.4 so a bump is its own change); patching the Flutter SDK (rejected — shared, global). Record the universal path as a follow-up once the runner toolchain is settled.

> Spike result (2026-12-08): `lipo <FlutterMacOS> -verify_arch arm64` → exit 0; `… -verify_arch arm64 x86_64` → exit 1 on Xcode 27.2 (`lipo -version` usage banner, Build 27B52). A PATH-level `lipo` shim did **not** reach the failing call because it runs inside an Xcode build-script phase whose PATH Xcode controls. Hence the arch route, not a shim.

### D4 — Android: a universal APK signed by an explicit distribution identity
**Decided (owner): a dedicated distribution key** used only for GitHub APKs — a separate, stable signing identity (not the Play upload key). GitHub installs form their own self-consistent update lineage; a Play install and a GitHub install cannot update over each other (reinstall to switch), which is accepted. Add `flutter build apk --release` (one universal APK; `--split-per-abi` is a later optimization) and attach it to the release. Signing is the crux: `android-aab.sh release` signs with the **upload** key, but Play **re-signs** with the app-signing key, so an upload-key APK and the Play build have **different signatures** and cannot update over each other. This is a correctness/UX decision, not a mechanical one — deferred to Open Questions, and the APK asset is gated on it (ship the `.dmg` first if unresolved).

### D5 — Integrity and release shape
**Decided (owner): draft release for the owner to publish**, hand-written notes. Emit `SHA256SUMS` over the published assets (as `release-server.yml` does) so downloads are verifiable. Create the GitHub Release as a **draft** by default so the owner reviews assets and notes before it goes public. *Alternative (auto-publish):* available but off by default — publishing is owner-gated like everything outward-facing.

## Risks / Trade-offs

- **arm64-only excludes Intel Macs** → acceptable for v1 (Apple-Silicon intent); universal tracked as follow-up. Call it out in release notes. The arm64-only build also avoids the Xcode 27.2 `lipo -verify_arch` bug on any host (D3).
- **GitHub APK and Play install cannot update each other** → the APK uses the dedicated distribution key (D4), not Play's signing identity; accepted, noted in the release notes.
- **Signing material in CI** → the Developer ID `.p12` (+ password) and the reused `ASC_*` notary API key are encrypted GitHub Actions secrets in the `release` environment, imported into a temporary keychain for the macOS job and never logged. The exposure surface is the CI secret store, not a runner keychain; the environment's owner-approval gate limits who can trigger use.
- **A platform build can fail or be unavailable** (the macOS job runs on GitHub-hosted `macos-latest`) → the release job tolerates a missing platform artifact and still publishes the rest, rather than failing the tag; the store jobs are unaffected.

## Migration Plan

Additive to `release-app.yml`; no existing behavior changes. First real exercise is the next `app-v*` tag. Rollback: revert the workflow/scripts; the store-upload jobs are independent and keep working. Already-published releases are deleted/edited by the owner on GitHub.

## Resolved decisions (owner, 2026-12-08)

1. **macOS build host & secrets (D2):** **imported GitHub Actions secrets** — build on a hosted runner with the Developer ID `.p12` + notary credentials stored as encrypted CI secrets (not the self-hosted `xcode-27` runner).
2. **Target arch (D3):** **arm64-only for v1.** Universal is a later step.
3. **Android APK signing (D4):** **a dedicated distribution key** for GitHub APKs (separate, self-consistent lineage; no cross-migration with Play installs).
4. **Release shape (D5):** **draft for the owner** to publish; release notes hand-written.

## Open Questions

- Release-notes automation (changelog generation) — deferred, hand-written for now.

## Verification (2026-12-18)

- **Secrets (task 1.5):** the `release` environment holds `MACOS_DEVELOPER_ID_P12_B64`,
  `MACOS_DEVELOPER_ID_P12_PASSWORD`, the `ANDROID_DISTRIBUTION_*` three and the reused
  `ASC_*` notary key; the distribution key's public fingerprint is in
  `app/store/signing.md`. No further secret is needed.
- **Real tag (task 5.2):** `app-v1.12.0+22` ran every job green, including
  `macos → notarized .dmg`, and its release carries `vyajena-1.12.0-22-macos-arm64.dmg`,
  `vyajena-1.12.0-22-android.apk` and `SHA256SUMS`; each line of `SHA256SUMS` equals the
  SHA-256 GitHub computed for that asset.
- **Release notes (task 5.3):** README "Release" says arm64-only, how to install the
  APK, and how to verify the download.
- **One more device of the same user:** the Mac app runs the same core, so read marks
  converge with the user's phones (change `cross-device-read-state`; its widget test runs
  on macOS too). The Mac app posts no OS notifications yet, so there it is badges and
  mention marks only.
- **Still the owner's (task 3.3):** install the APK on a stock Android phone.
