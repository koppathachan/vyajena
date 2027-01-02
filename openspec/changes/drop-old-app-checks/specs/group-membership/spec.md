## MODIFIED Requirements

### Requirement: An outdated device keeps its place
A device whose app is below the minimum version SHALL keep its leaf and its account: neither
the server nor a client SHALL remove it because its app is old. While its leaf is in a
group, the group SHALL go on working for everybody else, and a commit that needs every
member's app SHALL be refused and change nothing (admin-roles: Admin sets reach only version 6
apps; device-pause: Pause needs every member's app; invite-proof: The lobby names who may
invite). It SHALL NOT weaken the invite proof: a person without a valid one is not added.
When the app is updated, the device SHALL be the same device of the same user, and SHALL
renew its leaf at once (Own leaf rotation). A device that is never updated leaves when its
user unlinks it or an admin evicts it (device-pause: Quiet devices list). The server and
the client enforce this.

#### Scenario: Dora's old phone in the lobby
- **WHEN** Dora's phone runs an app from before 1.21.0 and its leaf is in the lobby
- **THEN** Alice and Bob go on chatting, letting people in cannot be turned on, and Eve, who
  has no proof, waits for Alice to compare numbers

#### Scenario: Dora updates
- **WHEN** Dora updates her app and it connects
- **THEN** she is in the lobby with the same device and her history, its leaf lists the
  current capabilities, and Alice can turn on letting people in

#### Scenario: Dora's old phone is gone for good
- **WHEN** an admin evicts Dora's outdated phone
- **THEN** it leaves every group and holds none of them back any more

### Requirement: Re-add after an unusable Welcome
A device that cannot use a Welcome SHALL NOT stay out of the group for good.
When the core refuses a Welcome (it cannot be staged, or a leaf fails the
identity checks), and when a non-admin device's core starts with an account
but no group, it SHALL call `Keys.RequestReadd` with the refused Welcome's `server_seq` (0 at
start), its error text cut to `MAX_READD_REASON_BYTES`, and fresh KeyPackages.
The server SHALL answer `READD_OUTCOME_ASKED` only for a non-revoked member device
in the tree that is not already inactive, has no Welcome queued after
`refused_welcome_seq`, and has asked fewer than `MAX_READD_REQUESTS_PER_DAY`
times in the last 24 hours; then, in one transaction, it SHALL replace all of
the device's KeyPackages with the new ones, mark the device inactive and back
(issuing its external Remove proposal), and send a `RejoinNotice` for it to the
devices that may re-add it, which re-add it as in Automatic re-add. Otherwise
the server SHALL change nothing and answer `READD_OUTCOME_NOT_A_MEMBER`,
`READD_OUTCOME_WELCOME_QUEUED` or `READD_OUTCOME_LIMIT_REACHED`. The server enforces who may ask and how often; the
re-adding device enforces the identity checks, so the server can still add no one.

#### Scenario: Bob's phone refuses its Welcome
- **WHEN** the admin's phone adds Bob's new phone and Bob's core cannot stage
  the Welcome
- **THEN** Bob's core calls `Keys.RequestReadd` with the Welcome's `server_seq`
  and the error, the server answers `READD_OUTCOME_ASKED` and sends the admin's
  phone a `RejoinNotice`, the admin's phone commits Remove + Add from one of
  Bob's new KeyPackages, and Bob's phone joins from the new Welcome

#### Scenario: Stuck from an older build
- **WHEN** Bob's phone refused its Welcome on a build without this
  requirement, and starts again on one with it
- **THEN** its core calls `Keys.RequestReadd` with `refused_welcome_seq` 0, and
  is re-added the same way

#### Scenario: Still waiting for the first add
- **WHEN** Bob's new phone starts before any admin device has added it
- **THEN** the server answers `READD_OUTCOME_NOT_A_MEMBER`, stores none of the
  KeyPackages in the request, and Bob's phone waits for its first add as before

#### Scenario: Welcome on its way
- **WHEN** Bob's phone asks at start while its Welcome is still queued
- **THEN** the server answers `READD_OUTCOME_WELCOME_QUEUED` and changes nothing

#### Scenario: Welcome refused again and again
- **WHEN** Bob's phone has asked `MAX_READD_REQUESTS_PER_DAY` times in the last
  24 hours and refuses another Welcome
- **THEN** the server answers `READD_OUTCOME_LIMIT_REACHED` and changes nothing,
  and Bob's phone asks again at its next start after the window

#### Scenario: The server cannot add anyone with it
- **WHEN** a dishonest server sends the admin's phone a `RejoinNotice` for a device
  whose KeyPackage does not carry a certificate signed by its user's pinned
  identity key
- **THEN** the admin's phone refuses to add it, as for every add
