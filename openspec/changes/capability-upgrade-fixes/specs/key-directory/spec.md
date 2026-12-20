## MODIFIED Requirements

### Requirement: KeyPackage upload
A device SHALL upload MLS KeyPackages with `Keys.UploadKeyPackages`: one-time
KeyPackages plus exactly one last-resort KeyPackage. The server SHALL accept a
KeyPackage only if it parses, uses ciphersuite
`MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519`, its credential carries the
uploading device's certificate, its signature key equals that certificate's
MLS signature key, and its leaf capabilities list the admin group-context
extension type (`0xF0A1`), without which the device could not be added to the
group. When the request sets `replace_one_time`, the server SHALL delete every
one-time KeyPackage it holds for the uploading device and store the new ones in
the same transaction, so no fetch sees a mix; without it, the new ones are added
to those already stored.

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

#### Scenario: A replacing upload drops the old set
- **WHEN** Bob's phone holds 54 one-time KeyPackages on the server and uploads 20
  new ones with `replace_one_time`
- **THEN** the server holds exactly those 20 one-time KeyPackages for the phone,
  and Bob's tablet keeps all of its own

#### Scenario: A rejected replacing upload changes nothing
- **WHEN** Bob's phone uploads with `replace_one_time` and one KeyPackage fails
  validation
- **THEN** the server rejects the upload and keeps the phone's old one-time
  KeyPackages

### Requirement: KeyPackage fetch
`Keys.FetchKeyPackages` SHALL take a user id, an optional list of device ids and
an optional `group_id`, and return, for each non-revoked device of that user, or
only for the listed devices when the list is given, one KeyPackage together with
the device certificate and the user's identity public key. When `group_id` names
a DM, the server SHALL return only KeyPackages whose capabilities list the DM
extension `0xF0A2`, leave out devices with neither a one-time nor a last-resort
KeyPackage that lists it, and SHALL reject the fetch with `PERMISSION_DENIED`
unless the caller's device is a member of that DM and `user_id` is one of its two
users. When `group_id` names a named group, the server SHALL return only
KeyPackages whose capabilities list the named-group extension `0xF0A3`, leave out
devices with none, and SHALL reject the fetch with `PERMISSION_DENIED` unless the
caller's device is a member of that group. The server SHALL consume KeyPackages
only for the devices it returns. The server SHALL hand out each one-time KeyPackage
at most once, the most recently uploaded matching one first, and SHALL fall back to
the last-resort KeyPackage when none remain.
The server SHALL reject a fetch for an unknown user with `NOT_FOUND`, a fetch
listing a device that is not a non-revoked device of that user with `NOT_FOUND`,
and a fetch for an unknown `group_id` with `NOT_FOUND`, consuming nothing.

#### Scenario: One-time KeyPackage is consumed
- **WHEN** two callers fetch KeyPackages for the same user
- **THEN** they receive different one-time KeyPackages for each device

#### Scenario: Newest KeyPackage first
- **WHEN** Bob's phone uploaded 20 one-time KeyPackages on Monday and 20 more on
  Friday, and the admin fetches Bob's KeyPackages
- **THEN** the server returns and consumes one of Friday's for the phone

#### Scenario: One-time KeyPackages exhausted
- **WHEN** a device has no one-time KeyPackages left
- **THEN** the server returns its last-resort KeyPackage

#### Scenario: Fetch for one device
- **WHEN** the admin's device re-adds Bob's phone and fetches with Bob's user id
  and only the phone's device id
- **THEN** the server returns and consumes a KeyPackage for the phone only, and Bob's
  tablet keeps all its one-time KeyPackages

#### Scenario: Unknown user
- **WHEN** a device fetches KeyPackages for a user id the server does not know
- **THEN** the server rejects the call with `NOT_FOUND`

#### Scenario: Fetch for a named group skips old devices
- **WHEN** the admin fetches Carol's KeyPackages with a named group's `group_id`
  and Carol's tablet still runs a version 2 app
- **THEN** the server returns and consumes a KeyPackage only for Carol's devices
  that list `0xF0A3`

#### Scenario: Non-member fetches for a named group
- **WHEN** Bob's phone, not a member of the "Weekend" group, fetches with that
  group's `group_id`
- **THEN** the server rejects the call with `PERMISSION_DENIED` and consumes nothing

## ADDED Requirements

### Requirement: An upgraded core replaces its KeyPackages
A core SHALL, on its first start with leaf capabilities its device's stored
KeyPackages may lack, upload a full set of one-time KeyPackages and a new
last-resort KeyPackage with `replace_one_time` set, and SHALL record that only
once the server accepted the upload. Every other
upload SHALL leave `replace_one_time` unset. The client enforces this.

#### Scenario: Bob's phone updates to an app with game push
- **WHEN** Bob's phone first starts an app that lists `0xF0A8`, holding 54
  one-time KeyPackages on the server from an older app
- **THEN** it uploads a full set listing `0xF0A8` with `replace_one_time`, and
  the next group that adds the phone gets a leaf listing `0xF0A8`

#### Scenario: The upload fails and is retried
- **WHEN** that upload fails because the connection drops
- **THEN** the core retries it with `replace_one_time` on its next start or
  connection, until the server accepts it
