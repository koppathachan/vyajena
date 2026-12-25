# Delta: game-push

## MODIFIED Requirements

### Requirement: The referee announces its push key
The referee SHALL send `RefereeHello{public_key, key_id}` into a game group that
names it, and again after it rotates its key and when the group's member devices
change. While a member device other than its own has not registered, the referee SHALL
repeat the hello after each of `REFEREE_HELLO_REPEAT_DELAYS` in turn, then stop until
it restarts, the member devices change or the key rotates: a device can receive a hello
before the settings that name the referee, and drops it. A client SHALL accept a hello only if
its MLS sender's user is the group's `referee_user_id` and the group carries
`0xF0A4`, and SHALL drop any other hello without showing anything. The client
enforces acceptance; the referee enforces when it sends.

#### Scenario: Forged hello from a player
- **WHEN** Carol's device sends a `RefereeHello` with her own key into a game group
  whose referee is `ref@game`
- **THEN** every client drops it, and no device seals a registration to Carol's key

#### Scenario: A hello that came before the settings
- **WHEN** Alice's phone adds Bob's phone to a game group that holds the referee, and
  the referee's `RefereeHello` reaches Bob's phone before the `GroupSettings` naming
  `ref@game`
- **THEN** Bob's phone drops that hello, accepts the repeated one, and registers

#### Scenario: A device that never registers
- **WHEN** Alice's Mac, which has no push token, is in a game group
- **THEN** the referee repeats its hello once per delay in
  `REFEREE_HELLO_REPEAT_DELAYS` and then stops
