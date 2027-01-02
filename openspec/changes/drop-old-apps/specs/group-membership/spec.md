## ADDED Requirements

### Requirement: An outdated device keeps its place
A device whose app is below the minimum version SHALL keep its leaf and its account: neither
the server nor a client SHALL remove it because its app is old. While its leaf is in a
group, the group SHALL go on working for everybody else, and only what needs every
member's app SHALL stay off (admin-roles: Admin sets reach only version 6 apps;
device-pause: Pause needs every member's app; invite-proof: The lobby names who may
invite). It SHALL NOT weaken the invite proof: a person without a valid one is not added.
When the app is updated, the device SHALL be the same device of the same user, and SHALL
renew its leaf at once (Own leaf rotation). A device that is never updated leaves when its
user unlinks it or an admin evicts it (device-pause: Quiet devices list). The server and
the client enforce this.

#### Scenario: Dora's old phone in the lobby
- **WHEN** Dora's phone runs an app from before 1.21.0 and its leaf is in the lobby
- **THEN** Alice and Bob go on chatting, Alice's app names Dora when Alice turns on
  letting people in, and Eve, who has no proof, waits for Alice to compare numbers

#### Scenario: Dora updates
- **WHEN** Dora updates her app and it connects
- **THEN** she is in the lobby with the same device and her history, its leaf lists the
  current capabilities, and Alice can turn on letting people in

#### Scenario: Dora's old phone is gone for good
- **WHEN** an admin evicts Dora's outdated phone
- **THEN** it leaves every group and holds none of them back any more
