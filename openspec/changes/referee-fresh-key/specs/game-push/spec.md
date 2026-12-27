# Delta: game-push

## MODIFIED Requirements

### Requirement: The referee announces its push key
The referee SHALL send `RefereeHello{public_key, key_id}` into a game group that
names it, and again when the group's member devices change. It SHALL hold one key
pair per game group and SHALL announce a fresh one, with a `key_id` the group has not
seen, when it has sent no hello there since it was last added to the group, so that every
device posts again what the referee could not read while it was out. It SHALL also
announce a fresh one when a player's device whose `VyrdsDeviceKey` it does not hold
asked, under the group's current key, for its view of a Vyrds game, at most once per ask
and not before the current key is `REFEREE_FRESH_KEY_MIN_INTERVAL` old. A restart, a
device that never posts a key and a fresh key in another group SHALL cause no fresh key.
The referee SHALL keep a replaced key for `REFEREE_OLD_KEY_GRACE` and open what is
sealed to it. While a member device other than its own has not registered since the
group's key was made, the referee SHALL repeat the hello after each of
`REFEREE_HELLO_REPEAT_DELAYS` in turn, then stop until it restarts, the member devices
change or the group gets a fresh key: a device can receive a hello before the settings
that name the referee, and drops it. A client SHALL accept a hello only if its MLS
sender's user is the group's `referee_user_id` and the group carries `0xF0A4`, and SHALL
drop any other hello without showing anything. The client enforces acceptance; the
referee enforces when it sends.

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

#### Scenario: Keys posted while the referee was out
- **WHEN** Alice's and Bob's phones post their `VyrdsDeviceKey` while `ref@game` is
  stalled, and it is added to the group again and opens the game they started since
- **THEN** it announces a fresh key there, both phones post their keys and registrations
  again, and each gets its rack of that same game

#### Scenario: One lost device key
- **WHEN** Bob's phone asks for its view of a game and the referee holds no key of it
- **THEN** the referee announces one fresh key in that group, and no other before Bob's
  phone asks again under the new key

#### Scenario: A phone that is offline for days
- **WHEN** Bob's tablet is in the game group and has never posted a key
- **THEN** the referee keeps the group's key, however long the tablet is away and however
  often the referee restarts
