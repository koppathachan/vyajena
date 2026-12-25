## ADDED Requirements

### Requirement: Vyrds bodies
A `Content` SHALL be able to carry three Vyrds bodies, and `GameKind` SHALL have
the value `GAME_KIND_VYRDS = 2`:
- `VyrdsDeviceKey` (`Content.vyrds_device_key`, field 15): `hpke_public_key`, 32
  bytes;
- `VyrdsToReferee` (`Content.vyrds_to_referee`, field 16): the referee's `key_id`,
  the `game_id`, the HPKE `enc` and the `ciphertext` of a padded `VyrdsRequest` (`request_id` of
  16 random bytes, `game_id`, `move_number`, and either a sync request or a move
  as bytes);
- `VyrdsFromReferee` (`Content.vyrds_from_referee`, field 17): `game_id`,
  `move_number`, `public_view` as bytes, `sealed`, a list of
  `VyrdsSealedPart` (`device_id`, `enc`, `ciphertext` of a padded `VyrdsReply`
  holding the `request_id` it answers, a view, a refusal and a ruleset, each as
  bytes), and `ruleset` (field 5) as bytes.

All three SHALL be sent only into a hidden game group and always `silent`. A client
SHALL never show a placeholder for any of them and SHALL never count one as
unread. The result card of a Vyrds game stands in the history where the
`VyrdsFromReferee` that ended the game arrived (vyrds-games); it shows the game,
not the body. Only the Rust core and the referee SHALL serialize or parse them, and the
server SHALL never see them. What they mean is stated in vyrds-games. The client
enforces this.

#### Scenario: A move wakes nobody through the chat server
- **WHEN** Bob's phone sends a `VyrdsToReferee` while Alice's phone is offline
- **THEN** the envelope is `silent` and the chat server sends no wake ping for it

#### Scenario: Not in a chat
- **WHEN** a device receives a `VyrdsFromReferee` in a DM, a named group, the lobby
  or the channels group itself
- **THEN** it drops the body and shows nothing

#### Scenario: A member who does not play
- **WHEN** Carol's phone receives a `VyrdsToReferee` from Bob in a game group
- **THEN** it shows nothing, counts nothing as unread and cannot open it

### Requirement: Per-game settings travel in the profile
A user's `Profile` SHALL carry `vyrds_on` (`optional bool`, field 11: the user
plays Vyrds) and `pipopipette_off` (`optional bool`, field 12: the user does not
play Pipopipette). Clients SHALL apply each only to the user whose device sent the
`Profile`. A `Profile` without a field SHALL leave its stored value alone, and
absent means false for both. A device SHALL adopt its own user's values from the
newest received `Profile` (by `Content.sent_at`) sent by another device of that
user, as it does for `games_off`. A device sending a `Profile` SHALL include each
value once it is set, and a profile backfilled to a new device
(device-history-sync: Profiles reach a new device from its own) SHALL carry them.
Both SHALL be sent only to the lobby, like every `Profile`, so the referee never
receives them. The client enforces this.

#### Scenario: Members learn that Alice plays Vyrds
- **WHEN** Alice's phone sends a `Profile` with `vyrds_on = true` to the lobby
- **THEN** every other member's device records it and offers her in the Vyrds
  player picker, and her tablet adopts Vyrds as on

#### Scenario: An older client's edit keeps the settings
- **WHEN** Alice's old laptop, which knows neither field, sends a `Profile` that
  changes only her display name
- **THEN** every updated device keeps Alice's `vyrds_on` and `pipopipette_off`

#### Scenario: Only Alice sets Alice's settings
- **WHEN** Carol's device sends a `Profile` with `vyrds_on = true`
- **THEN** clients record it for Carol only, never for Alice
