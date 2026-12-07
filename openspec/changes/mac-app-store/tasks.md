## 1. Spec + exploration (this change)

- [x] 1.1 No `.proto` change — MAS reuses the existing device-add and streaming RPCs; record that here (proto-first rule: nothing to change)
- [x] 1.2 Capture the MAS distribution requirements as a MODIFIED `desktop-macos-runtime` "Signed, notarized distribution" delta (direct `.dmg` no-sandbox + MAS sandboxed paths)
- [x] 1.3 Add the App Sandbox entitlement contract requirement (sandbox on, `network.client` on, nothing else) (spec: desktop-macos-runtime/mac-app-store-build-runs-under-the-app-sandbox)
- [x] 1.4 Add the sandbox-compatibility requirement for the login Keychain and the core data directory, incl. install isolation (spec: desktop-macos-runtime/keystore-and-data-directory-work-under-the-sandbox)
- [x] 1.5 Analyse the sandbox impact on `OsKeychain` and `CoreDataDir` in design.md (D3/D4) and frame owner decisions (a)–(d)
- [x] 1.6 `openspec validate mac-app-store --strict`

## 2. Owner decisions (blocking — must be answered before group 3)

- [ ] 2.1 (a) MAS only, or MAS **in addition to** the direct `.dmg`?
- [ ] 2.2 (b) Confirm the minimal entitlement set; decide whether an explicit `com.apple.security.keychain-access-groups` is wanted
- [ ] 2.3 (c) App Store Connect record: reuse the iOS bundle id `com.purplechaamba.vyajena` or a distinct macOS id?
- [ ] 2.4 (d) Accept that a MAS install is a separate device with no `.dmg`→MAS migration (re-add via the existing secondary-device flow)

## 3. Phase 0 spike — sandboxed Keychain (owner-gated; de-risks the one unproven assumption)

- [ ] 3.1 In `spikes/mac-app-store/` (git-ignored, throwaway) build a **sandboxed, Apple-Distribution-signed** macOS runner and prove `Core.open` → `open_key_store()` → `OsKeychain` → `get_or_create` roundtrips the five device secrets in the login Keychain under the app's own access group, no key file on disk (spec: desktop-macos-runtime/keystore-and-data-directory-work-under-the-sandbox)
- [ ] 3.2 Confirm `vyajena/platform` `dataDir` resolves inside the sandbox container and the core opens its store there, with no added file-access entitlement (spec: desktop-macos-runtime/keystore-and-data-directory-work-under-the-sandbox)
- [ ] 3.3 Record the spike result under design.md "Spike results" (D3/D4), then delete the spike

## 4. MAS build + packaging (owner-gated implementation — NOT in this change)

- [ ] 4.1 Add a MAS entitlements variant: `com.apple.security.app-sandbox` + `com.apple.security.network.client`, no incoming-server / file-access / camera / mic (spec: desktop-macos-runtime/mac-app-store-build-runs-under-the-app-sandbox)
- [ ] 4.2 Add `deploy/desktop/package-mas.sh`: Apple Distribution codesign with the MAS provisioning profile → signed `.pkg` → App Store Connect upload (no `notarytool`), leaving `package-macos.sh` (the `.dmg`) untouched (spec: desktop-macos-runtime/signed-notarized-distribution)
- [ ] 4.3 If the data-dir `<bundle-id>` suffix is dropped for the container, update `CoreDataDir` and its "NOT sandboxed" comment (optional tidy; path works either way)

## 5. Store provisioning + submission (owner-owed, outside the repo — NOT in this change)

- [ ] 5.1 Create the App Store Connect app record and the Mac App Store provisioning profile for the chosen bundle id (owner)
- [ ] 5.2 Install the *Mac Installer Distribution* cert alongside the existing *Apple Distribution* cert (team `XMVHK3YASX`) (owner)
- [ ] 5.3 Store-submission (privacy labels, `ITSAppUsesNonExemptEncryption`, screenshots, review) is tracked with the other store-submission work, not here (owner)
