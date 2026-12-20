## MODIFIED Requirements

### Requirement: KeyPackage upload
A device SHALL upload MLS KeyPackages with `Keys.UploadKeyPackages`: one-time
KeyPackages plus exactly one last-resort KeyPackage. The server SHALL accept a
KeyPackage only if it parses, uses ciphersuite
`MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519`, its credential carries the
uploading device's certificate, its signature key equals that certificate's
MLS signature key, and its leaf capabilities list the admin group-context
extension type (`0xF0A1`), without which the device could not be added to the
group. When the server stores an upload and before it hands out a device's
KeyPackage, it SHALL delete each of the device's stored one-time KeyPackages
that does not list every extension the device's last-resort KeyPackage lists:
an older app of the same device made it, and handing it out would add the device
to a group without a capability its current app has.

#### Scenario: Valid upload
- **WHEN** a device uploads 20 one-time KeyPackages and one last-resort KeyPackage
  that all pass validation
- **THEN** the server stores them for that device

#### Scenario: KeyPackage for another device
- **WHEN** a device uploads a KeyPackage whose credential names a different device
- **THEN** the server rejects the whole upload with `PERMISSION_DENIED`

#### Scenario: KeyPackage without the admin extension capability
- **WHEN** Bob's phone uploads a KeyPackage whose capabilities do not list
  extension type `0xF0A1`
- **THEN** the server rejects the whole upload with `INVALID_ARGUMENT` and stores
  nothing

#### Scenario: Upgraded app's upload supersedes stale KeyPackages
- **WHEN** Bob's phone holds 30 one-time KeyPackages from an older app that do
  not list `0xF0A8`, and its upgraded app uploads 5 one-time KeyPackages and a
  last-resort one that list it
- **THEN** the server deletes the 30 stale ones, keeps the 5 new ones, and the
  next fetch for the phone returns a KeyPackage that lists `0xF0A8`

#### Scenario: Stale KeyPackages left from before the fix
- **WHEN** a phone's stored one-time KeyPackages include old ones without
  `0xF0A8` while its last-resort KeyPackage lists it, and the admin fetches the
  phone's KeyPackages
- **THEN** the server deletes the stale ones first and hands out one that lists
  `0xF0A8`, signalling `LowKeyPackages` if fewer than five remain

#### Scenario: Top-up keeps current KeyPackages
- **WHEN** a device uploads 2 more one-time KeyPackages listing the same
  extensions as its 20 stored ones
- **THEN** the server keeps all 22
