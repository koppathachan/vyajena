## ADDED Requirements

### Requirement: The root secret lives only in the key store
The core SHALL keep the user's Vyrds root secret, 32 random bytes, only in the
key store (client-runtime: Key storage), under its own entry. It SHALL never write
it to SQLite, a log or any other file. The first device of a user to turn Vyrds on
SHALL make it from the operating system's random source. Logout SHALL delete it
with the device's other keys. The client enforces this.

#### Scenario: Alice turns Vyrds on first
- **WHEN** Alice turns Vyrds on on her phone and her `Profile.vyrds_on` was not
  true before
- **THEN** her core makes 32 random bytes and stores them in the iOS Keychain,
  and no database row or file holds them

#### Scenario: A copied database
- **WHEN** someone copies Alice's SQLite file but not her key store
- **THEN** they hold her game cards but cannot sign a request for any of her
  seats

#### Scenario: Logout
- **WHEN** Alice logs out on her phone
- **THEN** the key store entry of the root secret is deleted

### Requirement: The root secret never reaches Dart
No bridge call SHALL return the root secret or a key worked out from it, and none
SHALL take one. Signing a request for a seat SHALL happen in the core. The client
enforces this.

#### Scenario: The bridge surface
- **WHEN** the bridge's API is read
- **THEN** no function returns or takes the root secret, a seat key or a
  signature

### Requirement: A seat key is made for one game
The core SHALL work out the key of a seat from the root secret and the game id
with `vyrds_client::seat_key`, and SHALL use that key for that game only. It SHALL
NOT send the root secret to any server. The client enforces this.

#### Scenario: The same seat on two devices
- **WHEN** Bob's phone and tablet hold the same root secret and the same card
- **THEN** both work out the same seat key for that game

#### Scenario: Two games
- **WHEN** Bob sits in two games
- **THEN** the two seat keys differ, and the Vyrds server cannot tell from them
  that both are Bob's

### Requirement: The root secret reaches the user's other devices sealed
A device SHALL ask for the root secret when it turns Vyrds on while its user's
`Profile.vyrds_on` is already true, by sending `VyrdsSecretRequest{request_id,
recipient_hpke_key}` to the lobby, `silent`, with a fresh HPKE key pair whose
private key never leaves the core. A device that holds the root secret SHALL
answer with `VyrdsSecretGrant{request_id, kem_output, ciphertext, created_at}`,
`silent`, HPKE-sealed to that key. The HPKE `info` SHALL bind the label
`VYRDS_SECRET_HPKE_INFO` (`protocol::vyrds_root_secret`), the user id, the asking
device id and the `request_id`. The secret SHALL travel in no other way. The
client enforces this.

#### Scenario: Bob's tablet gets the secret from his phone
- **WHEN** Bob turns Vyrds on on his tablet after his phone
- **THEN** the tablet sends a `VyrdsSecretRequest` to the lobby, the phone
  answers with a `VyrdsSecretGrant`, and the tablet stores the opened secret in
  its key store

#### Scenario: The devices are never online together
- **WHEN** Bob's phone is offline when the tablet asks, and comes online an hour
  later while the tablet is off
- **THEN** the phone answers then, and the tablet opens the grant when it next
  connects

#### Scenario: What the lobby sees
- **WHEN** Carol's phone receives Bob's `VyrdsSecretRequest` and
  `VyrdsSecretGrant`
- **THEN** it shows nothing, cannot open the grant and stores neither

### Requirement: Only the user's own devices grant and accept
A device SHALL answer a `VyrdsSecretRequest` only when its MLS sender is a device
of the device's own user whose device certificate verifies under that user's
identity key, and SHALL accept a `VyrdsSecretGrant` only from such a sender and
only for a `request_id` it asked with. Any other request or grant SHALL be dropped
without an answer and without showing anything. The client enforces this.

#### Scenario: Carol asks for Bob's secret
- **WHEN** Carol's device sends a `VyrdsSecretRequest` to the lobby
- **THEN** Bob's phone sends no grant, because the sender's user is not Bob

#### Scenario: A grant nobody asked for
- **WHEN** Bob's tablet receives a `VyrdsSecretGrant` whose `request_id` it never
  sent
- **THEN** it drops the grant and its key store is unchanged

#### Scenario: A replayed grant
- **WHEN** Carol copies the phone's `VyrdsSecretGrant` and sends it again from her
  own device
- **THEN** Bob's tablet drops it, because the sender's user is not Bob

### Requirement: A device can start fresh when no other device answers
While a device waits for a grant, the Games screen SHALL say "Waiting for your
other device" and SHALL offer "Start fresh on this device". Starting fresh SHALL
make a new root secret on that device after a warning that games held on the
user's other devices will not show here. A device that holds a root secret and
sees another device of its user send `Profile` with `vyrds_on = true`, with no
grant having passed between the two, SHALL ask that device in the same way. A
device that receives a grant while it holds a secret SHALL keep the secret with the earlier `created_at`, except that a device holding
a seat in an unfinished game under its own secret SHALL keep its own until those
games have ended. The client enforces this.

#### Scenario: Bob lost his phone
- **WHEN** Bob's phone is gone, his tablet has waited for a grant, and he chooses
  "Start fresh on this device"
- **THEN** the tablet makes a new root secret, his old games do not show on it,
  and new games work

#### Scenario: Two devices turned on at the same moment
- **WHEN** Bob's phone and tablet each made a root secret before either saw the
  other's `Profile`, neither has joined a game, and the tablet's secret is older
- **THEN** after one request and grant both hold the tablet's secret
