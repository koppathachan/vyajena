## ADDED Requirements

### Requirement: Each platform maps to one release channel
The app's release artifacts SHALL be delivered on exactly one channel per platform: Android to Google Play, iOS to TestFlight / the App Store, and macOS as a direct-download Developer ID `.dmg`. The GitHub Release channel SHALL carry only the directly-installable artifacts (macOS `.dmg`, Android `.apk`); it SHALL NOT carry an iOS artifact, because an IPA is not installable without ad-hoc or enterprise provisioning. CI enforces which artifact goes to which channel.

#### Scenario: iOS is never attached to the GitHub Release
- **WHEN** the `release-app` workflow runs for an `app-v*` tag and reaches the `gh release create` step
- **THEN** the release's assets include the macOS `.dmg` and the Android `.apk` but no `.ipa`, and the iOS build is delivered only to TestFlight

#### Scenario: A user downloads the macOS app from the release
- **WHEN** Alice opens the GitHub Release for a given `app-v*` tag
- **THEN** she can download a notarized `.dmg` and install the app without a store account

### Requirement: A GitHub Release is published per app tag
CI SHALL create a GitHub Release for each `app-v<x.y.z>+<build>` tag, carrying the macOS `.dmg`, a universal Android `.apk`, and a `SHA256SUMS` file, mirroring the server's `release-server` flow. The release job SHALL run after the platform build jobs and attach whichever platform artifacts were produced, rather than failing the tag when one platform's self-hosted build is unavailable.

#### Scenario: Release assembled on a tag
- **WHEN** the `app-v1.10.0+19` tag is pushed and the macOS and Android jobs succeed
- **THEN** CI runs `gh release create app-v1.10.0+19` with the `.dmg`, the `.apk` and `SHA256SUMS` attached

#### Scenario: One platform artifact missing
- **WHEN** the self-hosted macOS job did not produce a `.dmg` for the tag
- **THEN** the release job still publishes the Android `.apk` and `SHA256SUMS`, and reports the missing `.dmg` rather than failing the whole tag

### Requirement: Published artifacts are integrity-verifiable
Every GitHub Release produced by this channel SHALL include a `SHA256SUMS` file covering each published binary asset, so a downloader can verify the artifact. CI computes it over exactly the assets it uploads.

#### Scenario: Checksums match the assets
- **WHEN** Bob downloads the `.dmg` and `SHA256SUMS` from a release and runs `shasum -a 256 -c SHA256SUMS`
- **THEN** the `.dmg` entry verifies against the downloaded file

### Requirement: Direct-download artifacts are release-signed and installable
A published macOS `.dmg` SHALL be Developer ID signed, notarized and stapled (capability `desktop-macos-runtime`). A published Android `.apk` SHALL be a release-signed universal APK that installs on a stock Android device. CI signs both; no signing key, certificate or notary credential is committed to the repository (design D3) — it lives in the self-hosted runner's keychain or in encrypted CI secrets.

#### Scenario: Notarized dmg opens without Gatekeeper override
- **WHEN** Alice opens the downloaded `.dmg` and drags the app to /Applications on a stock Mac
- **THEN** the app launches without a Gatekeeper block, because `stapler validate` passed in CI

#### Scenario: APK installs on a stock phone
- **WHEN** Bob installs the release `.apk` on a stock Android device with "install unknown apps" allowed
- **THEN** the package verifies its signature and installs

### Requirement: Publishing the release is owner-gated
The GitHub Release SHALL be produced behind the owner-approved `release` environment and SHALL default to a draft, so no app artifact becomes public without the owner. The owner enforces this via the environment approval and the draft-to-published step on GitHub.

#### Scenario: No release without approval
- **WHEN** an `app-v*` tag is pushed but the owner has not approved the `release` environment
- **THEN** the macOS build, the store uploads and the `gh release create` step do not run

#### Scenario: Owner publishes a staged draft
- **WHEN** CI has created the release as a draft with its assets attached
- **THEN** it stays unlisted until the owner publishes it on GitHub
