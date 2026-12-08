## 1. Resolve owner decisions (blockers)

- [ ] 1.1 Confirm the `xcode-27` runner holds the Developer ID identity + `vyajena-notary` profile, or decide to import them as GitHub Actions secrets (design D2)
- [ ] 1.2 Decide v1 architecture: arm64-only vs universal (design D3)
- [ ] 1.3 Decide the Android APK signing identity: dedicated distribution key / obtain Play's app-signing cert / accept separate installs (design D4) — gates all APK tasks
- [ ] 1.4 Decide release shape: draft vs auto-publish, and release-notes source (design D5)

## 2. macOS `.dmg` in CI

- [ ] 2.1 Add a `macos → .dmg` job to `release-app.yml` on `runs-on: xcode-27`, behind the `release` environment, running `deploy/desktop/package-macos.sh`
- [ ] 2.2 Apply the arch decision from 1.2 (e.g. `FLUTTER_XCODE_ARCHS=arm64`) so `flutter build macos` does not hit the Xcode 27.2 multi-arch `lipo -verify_arch` failure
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
