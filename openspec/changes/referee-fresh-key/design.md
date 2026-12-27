## Context

```mermaid
sequenceDiagram
    participant P as Player's device
    participant R as Referee
    Note over R: out of the group
    P--xR: VyrdsDeviceKey, SealedToReferee (once per key_id)
    Note over R: added again
    R->>P: RefereeHello(fresh key_id)
    P->>R: VyrdsDeviceKey, SealedToReferee, sync request
    R->>P: the running game's view, sealed to the device
```

The apps already do the right thing for another `key_id` (vyrds-games: The referee comes
back with a new key), so the repair is the referee's alone.

## Decisions

**D1. The trigger is "no hello since I was added".** The referee's core records the key id
of each hello it queues, in the row a player's device uses for the key it posted. The
transaction that joins a group from a Welcome already deletes that row. So a missing row
means the referee was added (again) since its last hello, however long ago and whether or
not the daemon ran then.

- **It heals what is broken today.** No group has the row when the updated daemon first
  starts, so each group gets one fresh key then, also where the referee came back, sent its
  hello and opened the game before the update. The game is stored, and each device asks
  for its view after it posted its key, so the same game goes on.
- **It is bounded.** One fresh key per Welcome, plus one per group at the first start. A
  restart finds the row and makes none. Whether devices answer plays no part, so an old
  app, Vyrds off or a phone that is offline for days causes no key.
- **Rejected:** a fresh key when a seated device's Vyrds key is missing for some time. It
  cannot tell a lost key from a device that never posts, and it misses moves lost while
  the referee was out: their devices' keys are held, but they wait for an answer. A fresh
  key clears those too.

**D2. The safety net is a device that asks.** A player's device posts its key before it
asks for its view. So a request sealed to the group's current key, from a player's device
whose key is not held, proves the key got lost some other way (its message failed). The
referee notes it as a `vyrds_device_keys` row with an empty key, which survives a restart
and is replaced by the real key. The group gets a fresh key when the ask is not older than
its current key and that key is at least `REFEREE_FRESH_KEY_MIN_INTERVAL` old. The fresh
key is newer than the ask, so one ask never gives two keys. A device that never asks gives
none. A member without a seat asks without posting a key and is left out.

**D3. One key per game group.** One key for all groups would make each repair send a hello
to every group, and each device a key and a registration in every group. The key of a group
is the one its last hello named (`push_hellos.key_id`), so the store needs no migration. A
fresh key costs one hello, and per device at most one key, one registration and one sync
request, in that group only. At the first start after the update that happens once in every
group.

**D4. Old keys.** A key no group uses any more is retired when the next fresh key is
announced and kept for `REFEREE_OLD_KEY_GRACE`, so requests and registrations sealed to it
still open.

**D5. Registrations.** They have the same fault: a device sends one per `key_id`, so one
sent while the referee was out is lost, and the repeated hello with the same key brings
nothing. The fresh key brings them again. The hello is repeated until each device
registered since the group's key was made; a registration under an earlier key no longer
stops it, because the device may have dropped the fresh hello. Until a device registers
again, its earlier registration still gets its pushes. An unknown key id sends the same
hello again, never a fresh key.

## Limits

- A `GameStart` or `GameJoin` sent while the referee is out is not sent again, by a phone
  or by a fresh key. The referee never learns of that game; the players start another.
- An older `refereed` reads the store: it takes the newest key and announces it in every
  group.
