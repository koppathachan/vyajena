## ADDED Requirements

### Requirement: Vyrds invite card
A `Content` SHALL be able to carry a `VyrdsInvite` body (`Content.vyrds_invite`,
field 15): `game_id` (16 bytes), `join_secret` (32 bytes), `name_key` (32 bytes),
`server_pin` (32 bytes, the SHA-256 SubjectPublicKeyInfo pin of the Vyrds server
the game is on), `seats` (2 to 4) and `invited_user_ids` (`seats - 1` user ids,
the sender left out). It SHALL be sent as an ordinary application message of the
chat the game was started in, not `silent`, and in a channel with that channel's
`channel_id`. Only the Rust core SHALL serialize or parse it, and the server SHALL
never see it. A client that does not know the body SHALL show the placeholder for
an unknown body type (Inner content format). The sizes and the count are checked
by the receiving core (vyrds-games: A card is checked before anything is sent).
The client enforces this.

#### Scenario: Alice invites Bob
- **WHEN** Alice starts a Vyrds game with Bob in their DM
- **THEN** her core encrypts a `Content` with a `VyrdsInvite` body holding the
  game id, the join secret, the name key, her server's Vyrds pin, `seats = 2` and
  `invited_user_ids = ["bob@srv"]`

#### Scenario: The server sees a message
- **WHEN** the envelope with that card reaches the server
- **THEN** the server sees one `APPLICATION` envelope of the DM that is not
  `silent`, and nothing that says it is a game

#### Scenario: An older app
- **WHEN** Dave's older app decrypts a `Content` with a `VyrdsInvite` body
- **THEN** it shows the placeholder saying the message needs a newer app version,
  and does not fail

### Requirement: Vyrds setting travels in the profile
A user's `Profile` SHALL carry `vyrds_on` (`optional bool`, field 11): true means
at least one of the user's devices has Vyrds on (vyrds-games: Vyrds is turned on
per device). Clients SHALL apply it only to the user whose device sent the
`Profile`. A `Profile` without the field SHALL leave the stored value alone, and
absent means false. A device SHALL NOT turn Vyrds on for itself because it
received `vyrds_on = true` from another device of its own user. A device sending
a `Profile` SHALL include the user's current value once one is set, and a profile
backfilled to a new device (device-history-sync: Profiles reach a new device from
its own) SHALL carry it. The field SHALL be sent only to the lobby, like every
`Profile`. The client enforces this.

#### Scenario: Members learn that Alice plays Vyrds
- **WHEN** Alice's phone sends a `Profile` with `vyrds_on = true` to the lobby
- **THEN** every other member's device records that Alice plays Vyrds, and offers
  her in the Vyrds player picker

#### Scenario: Alice's tablet does not follow
- **WHEN** Alice's tablet receives that `Profile`
- **THEN** it records the value for Alice and leaves its own Vyrds switch off

#### Scenario: An older client's edit keeps the setting
- **WHEN** Alice's old laptop, which knows no `vyrds_on`, sends a `Profile` that
  changes only her display name
- **THEN** every updated device keeps Alice's `vyrds_on = true`

#### Scenario: Only Alice sets Alice's setting
- **WHEN** Carol's device sends a `Profile` with `vyrds_on = true`
- **THEN** clients record it for Carol only, never for Alice

### Requirement: Vyrds secret bodies are silent and for own devices
A `Content` SHALL be able to carry a `VyrdsSecretRequest` body
(`Content.vyrds_secret_request`, field 16: `request_id` of 16 random bytes and
`recipient_hpke_key`) and a `VyrdsSecretGrant` body (`Content.vyrds_secret_grant`,
field 17: `request_id`, `kem_output`, `ciphertext` and `created_at`). Both SHALL
be sent only to the lobby and always `silent`. A client SHALL never show either,
SHALL never count either as unread, and SHALL drop one whose MLS sender is not a
device of its own user (vyrds-root-secret: Only the user's own devices grant and
accept). The client enforces this.

#### Scenario: A request wakes nobody
- **WHEN** Bob's tablet sends a `VyrdsSecretRequest` to the lobby while every
  other device is offline
- **THEN** the envelope is `silent` and the server sends no wake ping for it

#### Scenario: Another member's device
- **WHEN** Carol's phone decrypts Bob's `VyrdsSecretGrant`
- **THEN** it shows nothing, counts nothing as unread and keeps no copy
