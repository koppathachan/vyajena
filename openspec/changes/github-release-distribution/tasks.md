## 1. Owner decisions (resolved 2026-12-08)

- [x] 1.1 macOS build host: import the Developer ID `.p12` + notary creds as GitHub Actions secrets (design D2)
- [x] 1.2 Architecture: arm64-only for v1 (design D3)
- [x] 1.3 Android APK signing: a dedicated distribution key (design D4)
- [x] 1.4 Release shape: draft for the owner to publish, hand-written notes (design D5)
- [ ] 1.5 Generate the dedicated Android distribution keystore and store it (+ the Developer ID `.p12` and notary creds) as GitHub Actions secrets; record fingerprints in `app/store/signing.md`

## 2. macOS `.dmg` in CI

- [ ] 2.1 Add a `macos → .dmg` job to `release-app.yml` behind the `release` environment: import the Developer ID cert + notary creds from secrets into a temp keychain, then run `deploy/desktop/package-macos.sh`
- [ ] 2.2 Build arm64-only (`FLUTTER_XCODE_ARCHS=arm64`) so `flutter build macos` does not hit the Xcode 27.2 multi-arch `lipo -verify_arch` failure
- [ ] 2.3a Fix `package-macos.sh` nested signing: sign every nested `.framework` bundle and `.dylib` with Developer ID + hardened runtime + secure timestamp before the app (the current `find -type f -name '*.framework'` matches nothing, so frameworks fail notarization)
- [ ] 2.3 Upload the stapled `.dmg` as a workflow artifact for the release job
- [ ] 2.4 Verify `stapler validate` passes in CI and the job fails loudly if notarization is rejected

## 3. Android sideload APK

- [ ] 3.1 Add an APK build (universal `flutter build apk --release`) signed per decision 1.3, parallel to `android-aab.sh`
- [ ] 3.2 Upload the `.apk` as a workflow artifact for the release job
- [ ] 3.3 Confirm the APK installs on a stock Android device (spec `app-distribution`: APK installs on a stock phone)

## 4. GitHub Release job

- [ ] 4.1 Add a final `release` job that depends on the platform jobs, downloads their artifacts, and tolerates a missing platform artifact (spec: one platform artifact missing)
- [ ] 4.2 Compute `SHA256SUMS` over the gathered assets (mirror `release-server.yml`)
- [ ] 4.3 `gh release create "$TAG"` with the `.dmg`, `.apk` and `SHA256SUMS`, as a draft per decision 1.4; never attach an `.ipa`
- [ ] 4.4 Keep all signing material out of the repo (design D3); no key/cert/notary credential committed or logged

## 5. Verify and document

- [ ] 5.1 Dry-run path (`workflow_dispatch`) builds artifacts without uploading or publishing, consistent with the existing dry-run jobs
- [ ] 5.2 Exercise on a real `app-v*` tag; confirm the draft release carries the expected assets and `SHA256SUMS` verifies
- [ ] 5.3 Note the arm64-only limitation (if chosen) and the APK install instructions in the release notes / README
- [ ] 5.4 `openspec validate github-release-distribution --strict` passes
