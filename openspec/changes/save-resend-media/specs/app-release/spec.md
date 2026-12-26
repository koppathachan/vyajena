## MODIFIED Requirements

### Requirement: Declared permissions
The Android release manifest SHALL request exactly `INTERNET`, `ACCESS_NETWORK_STATE`,
`POST_NOTIFICATIONS`, `RECORD_AUDIO` (voice messages), `WAKE_LOCK`,
`com.google.android.c2dm.permission.RECEIVE` and, only up to Android 9
(`maxSdkVersion="28"`), `WRITE_EXTERNAL_STORAGE` (saving to the gallery), of the permissions a
user or the system grants; the app's own signature-level
`<package>.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` that AndroidX adds is not one. The iOS app
SHALL declare exactly the usage descriptions `NSCameraUsageDescription`,
`NSMicrophoneUsageDescription` and `NSPhotoLibraryAddUsageDescription` (add-only, never
reading the library), no background mode and no capability beyond the keychain, Push
Notifications (`aps-environment`) and the App Group of its share extension. Invites name the
relay's public name, so iOS never asks for local network access. The release check enforces
this on the merged manifest and the built `Info.plist`.

#### Scenario: Merged manifest
- **WHEN** the release check reads the bundle's merged `AndroidManifest.xml`
- **THEN** it lists the permissions above and no other permission besides
  the app's own `com.purplechaamba.vyajena.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION`

#### Scenario: iOS never reads the photo library
- **WHEN** the release check reads the built `Info.plist`
- **THEN** it has `NSPhotoLibraryAddUsageDescription` and no `NSPhotoLibraryUsageDescription`

#### Scenario: First connect on an iPhone
- **WHEN** Bob, on a real iPhone, joins from an invite naming
  the relay host on port 443
- **THEN** iOS asks for no permission and `Devices.Register` succeeds
