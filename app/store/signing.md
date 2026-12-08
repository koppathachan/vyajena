# Release signing: public fingerprints only

app-release design D3. The keys themselves live with the owner, outside the
repo, never in CI (`~/.vyajena-release/`, passwords in the macOS Keychain, a
backup in the password manager). This file holds only **public** certificate
fingerprints, which `release-check.sh` compares against the bundle's signer.

Recorded 2026-11-15 (CN=Akhil Sasidharan, O=purplechaamba.com, C=IN). After
a new upload key (or a Play upload key reset), replace it with the output of:

    keytool -list -v -keystore ~/.vyajena-release/upload.jks -alias upload | grep SHA256

Upload key SHA-256: 64:EE:5E:F6:92:76:BA:18:D7:A8:E0:BB:25:7D:44:84:7A:FC:C4:42:13:96:3C:32:55:1B:EA:76:F1:BA:4F:38

Play App Signing key: held by Google. Its SHA-256 (Play Console › Test and
release › App integrity) is not needed by the check.

## Direct-download release (GitHub Release) — github-release-distribution

The `release-app` workflow also builds a macOS `.dmg` and an Android `.apk` into
a **draft** GitHub Release. The secrets below live in the `release`
environment only (never in the repo); the owner creates them (task 1.5).

**Android APK — dedicated distribution key** (not the Play upload key; Play
re-signs, so a GitHub APK and a Play install cannot update each other).
Create it once, outside the repo, alias `distribution`:

    keytool -genkeypair -keystore distribution.jks -alias distribution \
      -keyalg RSA -keysize 4096 -validity 10000
    base64 -i distribution.jks | pbcopy        # -> ANDROID_DISTRIBUTION_KEYSTORE_B64
    keytool -list -v -keystore distribution.jks -alias distribution | grep SHA256

Secrets: `ANDROID_DISTRIBUTION_KEYSTORE_B64`, `ANDROID_DISTRIBUTION_STORE_PASSWORD`,
`ANDROID_DISTRIBUTION_KEY_PASSWORD` (the APK also reuses
`ANDROID_GOOGLE_SERVICES_JSON_B64`, so push works). Record the public
fingerprint on the line below; `android-apk.sh` refuses to release while it is
missing and checks the built APK's signer against it.

Distribution key SHA-256: E0:F6:EB:30:F7:DF:34:03:17:8D:E7:6B:3A:70:4C:70:07:7A:BC:59:37:67:2E:2B:3B:1F:89:06:A4:5A:58:2B

This is the published (public) fingerprint of the key that signs the GitHub
Release APKs: users, and tools such as Obtainium, can verify a downloaded APK's
signer against it (`apksigner verify --print-certs app.apk`). It is a public
certificate fingerprint, not a secret.

**macOS `.dmg`** (team `XMVHK3YASX`, arm64-only): `MACOS_DEVELOPER_ID_P12_B64`
(the "Developer ID Application" cert + private key exported as `.p12`, then
base64) and `MACOS_DEVELOPER_ID_P12_PASSWORD`. Notarization reuses the existing
App Store Connect API key (`ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_KEY_P8_B64`, the
same ones the iOS upload uses); it needs a role that may notarize (Developer or
above). The cert is imported into a temporary keychain that is deleted when the
job ends.
