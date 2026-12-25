## ADDED Requirements

### Requirement: A device gets a knock handle from its chat server
The chat server SHALL give an authenticated device a new knock handle on
`Knocks.CreateHandle`: `KNOCK_HANDLE_BYTES` (32) random bytes
(`protocol::vyrds_knock`), with the time it expires. It SHALL store with the
handle only the user, the device that asked and the creation time, and SHALL take
no game id, seat or other argument. `Knocks.ReleaseHandles` SHALL delete the
named handles that belong to the caller's user and SHALL answer the same whether
or not a handle existed. The server enforces this.

#### Scenario: Bob's phone asks for a handle
- **WHEN** Bob's phone calls `Knocks.CreateHandle`
- **THEN** the server answers 32 random bytes and an expiry 30 days ahead, and its
  table row holds Bob's user id, his phone's device id and the time, and nothing
  about a game

#### Scenario: Releasing someone else's handle
- **WHEN** Carol's phone calls `Knocks.ReleaseHandles` with one of Bob's handles
- **THEN** the server answers as for any release and Bob's handle is still live

#### Scenario: No session
- **WHEN** `Knocks.CreateHandle` is called without a valid session token
- **THEN** the server rejects it with `UNAUTHENTICATED`

### Requirement: One handle per game
A device SHALL ask for a separate knock handle for each Vyrds game it sits in and
SHALL give a handle to one seat only, with `SetKnockHandle`. It SHALL NOT give the
same handle to two seats, and SHALL NOT give the Vyrds server a push token, a user
id or a device id. The client enforces this.

#### Scenario: Bob sits in two games
- **WHEN** Bob's phone joins a second Vyrds game
- **THEN** it calls `Knocks.CreateHandle` again and registers the new handle on
  the second seat, and the two seats hold different handles

### Requirement: The knock endpoint is a local socket
The chat server SHALL serve `vyrds.v1.KnockService` only on a Unix socket: the
listener the service manager hands it, or else one it creates at `[knock] socket`.
It SHALL NOT serve it on a TCP port, on its public listener or through the relay,
and it SHALL serve nothing else on that socket. Who may call SHALL be whoever the
socket's permissions admit; the deployment admits the Vyrds server's system user
only. With no `[knock]` setting and no handed listener the server SHALL serve no
knock endpoint. The server enforces where it listens; the deployment enforces who
can connect.

#### Scenario: A knock over the public listener
- **WHEN** someone calls `vyrds.v1.KnockService/Knock` on the server's TLS port
- **THEN** the server answers `UNIMPLEMENTED` and wakes nobody

#### Scenario: Another local user
- **WHEN** a process that is not in the knock socket's group tries to connect to
  it
- **THEN** the connect fails with a permission error

#### Scenario: No knock setting
- **WHEN** the server starts with `[vyrds]` set and no `[knock]`
- **THEN** it logs that turn alerts are off and serves no knock endpoint

### Requirement: A knock tells the caller nothing
The chat server SHALL answer `Knock` with an empty `KnockResponse` whether the
handle is live, expired or unknown, and whether or not anybody was woken. It SHALL
refuse only a handle that is not `KNOCK_HANDLE_BYTES` long, with
`INVALID_ARGUMENT`. It SHALL answer before it sends any wake. The server enforces
this.

#### Scenario: An unknown handle
- **WHEN** the Vyrds server knocks with 32 bytes that are no handle
- **THEN** the chat server answers `KnockResponse{}` and wakes nobody

#### Scenario: A live handle
- **WHEN** the Vyrds server knocks with Bob's live handle
- **THEN** the answer is the same `KnockResponse{}`

### Requirement: A knock wakes the user's devices that hold handles
On a knock with a live handle, the chat server SHALL wake each device of the
handle's user that holds at least one live handle of its own, and no other device.
A device with an open `Connect` stream SHALL get `ServerFrame{knocked}`, an empty
frame. A device with no open stream and a push token SHALL get one
`Notifier.Send` with `GameWakePayload` (push-notifier: The notifier builds every
payload from a closed allow-list). A user who muted the whole app
(notification-prefs: Mute the whole app) SHALL get no push for a knock. The server
enforces this.

#### Scenario: Bob's phone is offline
- **WHEN** Alice moves, the Vyrds server knocks with the handle Bob's phone
  registered, and Bob's phone has no open stream
- **THEN** the chat server calls `Notifier.Send` once with the phone's token and
  `GameWakePayload{}`

#### Scenario: Bob's tablet holds a handle too
- **WHEN** the knock names the handle Bob's phone registered, and his tablet holds
  a live handle of its own
- **THEN** both the phone and the tablet are woken

#### Scenario: Bob's laptop never turned Vyrds on
- **WHEN** Bob's laptop holds no handle
- **THEN** a knock for Bob does not reach the laptop

#### Scenario: Bob has the app open
- **WHEN** the knock arrives while Bob's phone has an open stream
- **THEN** the phone gets `ServerFrame{knocked}` and no push

#### Scenario: The whole app is muted
- **WHEN** Bob muted the whole app and a knock arrives for his handle
- **THEN** the chat server sends no push for it

### Requirement: Knock wakes are limited per device
The chat server SHALL send at most one knock push to a device per
`KNOCK_WAKE_MIN_INTERVAL` (10 seconds). A knock inside the interval SHALL be held
and sent as one push when the interval ends. A knock wake SHALL NOT use up or
reset the message or nudge intervals of message-delivery, and SHALL add no entry
to any queue, so the catch-up sweep never repeats it. A knock push the notifier
did not send SHALL be dropped, not retried. The server enforces this.

#### Scenario: Three games move at once
- **WHEN** three knocks arrive for Bob's offline phone within two seconds
- **THEN** the chat server sends one push at once and one more when ten seconds
  have passed

#### Scenario: A knock does not starve a message
- **WHEN** a knock push was sent to Bob's phone three seconds ago and a new
  message is queued for it
- **THEN** the message's wake ping is sent as message-delivery says, as if the
  knock had not happened

#### Scenario: The notifier is restarting
- **WHEN** a knock arrives while the notifier's socket refuses connections
- **THEN** the chat server drops that wake and does not send it later

### Requirement: Handles expire and are capped
The chat server SHALL delete a knock handle `KNOCK_HANDLE_LIFETIME` (30 days)
after it was made, SHALL delete a device's handles when that device is revoked,
and SHALL delete a user's handles when the user is removed or deletes the account.
When a `Knocks.CreateHandle` would give a user more than
`MAX_KNOCK_HANDLES_PER_USER` (64), the server SHALL delete that user's oldest
handle first. The server enforces this.

#### Scenario: An old handle
- **WHEN** the Vyrds server knocks with a handle made 31 days ago
- **THEN** the chat server answers `KnockResponse{}` and wakes nobody

#### Scenario: A revoked tablet
- **WHEN** the admin's commit removes Bob's tablet and the server revokes it
- **THEN** the tablet's handles are deleted and later knocks for Bob reach only
  his phone

#### Scenario: The cap
- **WHEN** Bob holds 64 handles and his phone asks for one more
- **THEN** the server deletes his oldest handle and answers the new one

### Requirement: Handles are released when they are no longer needed
A device SHALL release a game's handle with `Knocks.ReleaseHandles` when the game
has ended, when Vyrds is turned off on the device and at logout. When the user
mutes the chat a game's card is in, the device SHALL clear that seat's handle
(`SetKnockHandle` with empty bytes) and release it; when the user unmutes the
chat, it SHALL register a new one. A device SHALL replace the handle of an
unfinished game once its stored handle is `KNOCK_HANDLE_RENEW_AFTER` (15 days)
old: a new handle to the seat, then the old one released. The client enforces
this.

#### Scenario: The game ends
- **WHEN** Bob's phone syncs a game and sees that it has ended
- **THEN** it calls `Knocks.ReleaseHandles` with that game's handle

#### Scenario: Bob mutes the DM
- **WHEN** Bob mutes his DM with Alice, where they play Vyrds
- **THEN** his phone calls `SetKnockHandle` with an empty handle for that seat and
  releases the handle, and Alice's moves there wake him no more

#### Scenario: A long game
- **WHEN** Bob's phone syncs a game whose handle it registered 16 days ago
- **THEN** it gets a new handle, registers it on the seat and releases the old one

### Requirement: The knock wake carries nothing
A knock push SHALL carry no handle, game, seat, sender, chat, count or reason: on
APNs an alert whose only text is the fixed "Game update", and on FCM a data
message whose only key is `v`. The `ServerFrame{knocked}` frame SHALL have no
field. The device SHALL learn whose turn it is only by asking the Vyrds server.
The notifier builds the push; the chat server enforces the empty frame.

#### Scenario: What Apple sees
- **WHEN** the chat server wakes Bob's iPhone for a knock
- **THEN** the APNs body's only text is "Game update", with no `queued`, `k` or
  `e`, and nothing in it names Bob, a chat or a game

### Requirement: A woken device syncs and alerts by itself
On a knock push or a `knocked` frame, a device with Vyrds on SHALL send
`SyncGame` for each unfinished Vyrds game it sits in, and SHALL post one local
notification "Your turn in Vyrds" for each game in which the turn has newly
passed to its seat, once per move number. A device with Vyrds off SHALL contact
nobody and post nothing. On iOS the notification extension SHALL leave a knock
push as "Game update" and SHALL open no connection. Tapping the alert SHALL open
the chat that holds the game whose turn passed to the user most recently, or the
chats list when no game waits. The client enforces this.

#### Scenario: Android, app closed
- **WHEN** Bob's Android phone, with Vyrds on, receives a knock push while the app
  is closed, and it is his turn in his game with Alice
- **THEN** the core sends `SyncGame` and the phone posts "Your turn in Vyrds" on
  the Games channel

#### Scenario: A second knock for the same move
- **WHEN** a second knock push arrives before Bob has moved
- **THEN** the phone posts no second notification for that game

#### Scenario: iPhone, locked
- **WHEN** Bob's locked iPhone receives a knock push
- **THEN** the lock screen shows "Game update" and the phone opens no connection

#### Scenario: A phone that turned Vyrds off
- **WHEN** a knock push reaches a phone on which Vyrds is off
- **THEN** the core contacts no Vyrds server and posts nothing

### Requirement: The chat server learns only handles and knocks
For Vyrds the chat server SHALL store and log nothing but the knock handle table
(handle, user, device, creation time) and, in its logs, that a knock was handled,
with the device id and no handle. It SHALL receive no game id, seat, move, score,
player list or Vyrds key in any RPC, frame or envelope field. What it newly learns
SHALL be limited to: which of a user's devices hold knock handles, how many, when
each was made, and when each is knocked. The client enforces what is sent; the
server enforces what is stored and logged.

#### Scenario: The server's view of a game between Alice and Bob
- **WHEN** Alice and Bob play a whole Vyrds game from their DM
- **THEN** the chat server has seen one encrypted application message it cannot
  read, two `Knocks.CreateHandle` calls, the knocks on those handles and two
  releases, and holds nothing that says the two handles belong to one game

#### Scenario: Log line
- **WHEN** the chat server handles a knock for Bob's phone
- **THEN** its log shows the device id and the outcome, and no handle bytes
