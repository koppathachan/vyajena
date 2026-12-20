## MODIFIED Requirements

### Requirement: Devices register sealed to the referee
A device SHALL send its registration as `SealedToReferee`, HPKE-sealed to the
referee's accepted key. The HPKE `info` SHALL bind the group id, the sending user,
the sending device and the referee's `key_id`. The plaintext `GamePushRegistration`
SHALL be padded to `GAME_PUSH_REG_PADDED_BYTES`. A device SHALL send it when it
accepts a hello, when its push token or game push key changes, when the user changes
the setting, when the user mutes or unmutes that group or the app, and, with
`unregister`, at logout, and not otherwise. A hidden game group has no mute of its
own: its registration SHALL carry the mute of the chat it belongs to (the DM, the
named group or the lobby), and muting or unmuting that chat counts as muting or
unmuting the group. The device that makes a mute change SHALL re-register as well as
the user's other devices. A registration the device queued but did not send (its
message failed) SHALL count as not sent, so the device sends it again when it may next
register. The client enforces this.

#### Scenario: New token re-registers
- **WHEN** Bob's iPhone gets a new APNs token
- **THEN** it rotates its game push key and sends one `SealedToReferee` to each
  refereed game group it is in, each the same size

#### Scenario: Muting a DM silences its games
- **WHEN** Bob mutes his DM with Alice on his phone, and the DM has a hidden game
  group
- **THEN** his phone re-registers in that game group with `muted` set, and the
  referee sends Bob no game push for that DM's games

#### Scenario: A failed registration goes out again
- **WHEN** Bob's phone queues a registration, then learns that Bob turned games off
  before it went out, so the message fails, and Bob later turns games back on
- **THEN** his phone sends that registration again and the referee stores it
