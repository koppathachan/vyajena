# channels Specification

## Purpose
Open themed rooms that every member can read and join: encrypted labels inside one
channels group, their directory and subscriptions, and the games played in them.
## Requirements
### Requirement: The channels group
The server SHALL hold at most one MLS group of kind `channels`. The admin's device
SHALL create it by calling `Admin.CreateChannelsGroup` with the `group_id` and its
epoch-0 GroupInfo and ratchet tree. The group context SHALL list the server as an MLS
external sender, SHALL name the admin in the `0xF0A1` extension and SHALL carry the
channels extension `0xF0A5`, and SHALL NOT carry `0xF0A2` or `0xF0A3`. The server
SHALL reject the call from a non-admin device with `PERMISSION_DENIED`, a state
without `0xF0A5` with `INVALID_ARGUMENT`, and a second channels group with
`ALREADY_EXISTS`. The server SHALL reject `Admin.CloseGroup` on it with
`FAILED_PRECONDITION`. Clients SHALL never list the channels group as a chat. The
server and the client enforce this.

#### Scenario: Admin creates the channels group
- **WHEN** the admin's device calls `Admin.CreateChannelsGroup` with valid epoch-0
  state that carries `0xF0A1` and `0xF0A5`
- **THEN** the server records a group of kind `channels` with that device as its only
  member

#### Scenario: Non-admin cannot create it
- **WHEN** Bob's device calls `Admin.CreateChannelsGroup`
- **THEN** the server rejects it with `PERMISSION_DENIED` and records no group

#### Scenario: Only one channels group
- **WHEN** the admin's device calls `Admin.CreateChannelsGroup` while one exists
- **THEN** the server rejects it with `ALREADY_EXISTS`

#### Scenario: The channels group cannot be closed
- **WHEN** the admin calls `Admin.CloseGroup` with the channels group's `group_id`
- **THEN** the server rejects it with `FAILED_PRECONDITION`

#### Scenario: Not a chat
- **WHEN** Alice's device has joined the channels group
- **THEN** `chats()` lists no row for the channels group itself

### Requirement: Everyone is in the channels group
The server SHALL send a `JoinNotice` naming the channels group to the admin's
connected member devices of that group, for each non-revoked device that is a lobby
member, is not a channels-group member, belongs to a user who is not removed, and
has a channels-capable KeyPackage. It SHALL send them when such a device uploads
KeyPackages, each time an admin device connects, and right after
`Admin.CreateChannelsGroup`. The first admin device to receive the notice SHALL fetch
a KeyPackage for that device, verify its certificate against the user's pinned
identity key, and commit its Add with the Welcome in one `COMMIT` envelope. Adding a
device SHALL cost one commit in the channels group, however many channels exist. The
server decides who gets the notice; the admin's device enforces the identity checks.

#### Scenario: A new user joins the channels group
- **WHEN** Dan's phone joins the lobby, and the channels group exists, and the admin's
  phone is connected
- **THEN** the server sends the admin's phone a `JoinNotice` for Dan's phone in the
  channels group, the admin's phone commits one Add, and Dan's phone receives the
  Welcome

#### Scenario: Existing members after the channels group is created
- **WHEN** the admin's device creates the channels group while Bob's phone is a lobby
  member
- **THEN** the server sends the admin's device a `JoinNotice` for Bob's phone and Bob's
  phone is added

### Requirement: Channels reach only version 5 apps
A version 5 core SHALL list the channels extension `0xF0A5` in every KeyPackage it
uploads. The server SHALL record whether each KeyPackage lists it. For the channels
group, the server SHALL return only `0xF0A5`-listing KeyPackages. It SHALL reject a
channels-group `COMMIT` that adds a leaf without `0xF0A5` with
`REJECTION_REASON_POLICY_VIOLATION`. An older device SHALL therefore never be added
or receive a channels-group envelope. After an upgrade, a version 5 core SHALL upload
fresh KeyPackages once, so it becomes channels-capable. The server and the client
enforce this.

#### Scenario: Old app is never added
- **WHEN** Carol's phone runs a version 4 app and is a lobby member
- **THEN** the server sends no `JoinNotice` for it in the channels group

#### Scenario: Add of an uncapable leaf
- **WHEN** a commit in the channels group adds a leaf whose capabilities do not list
  `0xF0A5`
- **THEN** the server rejects it with `REJECTION_REASON_POLICY_VIOLATION`

### Requirement: Commit authority in the channels group
In the channels group, the server SHALL apply the lobby's rule. It SHALL accept a
commit from an admin device, named in `0xF0A1`, with any proposals. From any other
device it SHALL accept a commit only if every proposal is an update of the
committer's own leaf, an Add or Remove of the committer's own user's devices, or a
Remove the server issued. Clients SHALL apply the same rule. Creating, joining,
leaving or archiving a channel SHALL never be a commit. The server and every client
enforce this.

#### Scenario: Member cannot add another member
- **WHEN** Bob's phone commits an Add of Carol's phone in the channels group
- **THEN** the server rejects it with `POLICY_VIOLATION`

#### Scenario: Creating a channel is no commit
- **WHEN** the admin creates `#music`
- **THEN** the channels group's epoch is unchanged

### Requirement: The channel directory
The admin's device SHALL describe every channel in a `ChannelDirectory` content body
sent in the channels group. Each entry SHALL carry its 16-byte `channel_id`, its name
and whether it is archived. The admin's device SHALL send the full directory after
each create or archive, and again after a commit that added devices, so new members
learn it. A directory envelope SHALL be `silent` and SHALL carry no
`Envelope.channel_id`. A client SHALL apply a `ChannelDirectory` only from an admin
device. It SHALL add channels it lacks and update their names. It SHALL treat
archiving as final, and SHALL NOT forget a channel that a later directory leaves out.
A directory SHALL hold at most `MAX_CHANNELS` entries. The client enforces this.

#### Scenario: A new member learns the channels
- **WHEN** the admin's phone adds Dan's phone to the channels group
- **THEN** it sends the full `ChannelDirectory`, and Dan's Channels list shows every
  channel that is not archived

#### Scenario: Directory from a non-admin
- **WHEN** Bob's phone sends a `ChannelDirectory` that names `#spam`
- **THEN** every client ignores it and shows no `#spam`

### Requirement: Admin creates a channel
Only an admin device SHALL create a channel. It SHALL pick a random 16-byte
`channel_id` and a name of 1 to `MAX_CHANNEL_NAME_CHARS` characters, using lowercase
letters, digits and `-`, unique among the channels it knows, and not `lobby`. It
SHALL create the channels group first if none exists, and SHALL refuse a channel
past `MAX_CHANNELS`. The creator SHALL be joined to the new channel; no other user
SHALL be. The client enforces this.

#### Scenario: Admin creates #music
- **WHEN** the admin creates a channel named `music`
- **THEN** every member's Channels list shows `#music` as not joined, and the admin's
  chat list shows `#music`

#### Scenario: Bad names are refused
- **WHEN** the admin tries to create `Music!`, `lobby`, or a second `music`
- **THEN** the core refuses it and sends nothing

#### Scenario: A member cannot create a channel
- **WHEN** Bob's device calls create channel
- **THEN** the core refuses it with `NotAdmin`

### Requirement: Admin archives a channel
An admin device SHALL archive a channel by sending a `ChannelDirectory` that marks it
archived. Clients SHALL then drop it from the Channels list and make it read-only.
They SHALL keep its history, and SHALL keep it in a joined user's chat list as a
closed chat. A post to an archived channel SHALL fail on the sending device with
`ChatClosed`. No channel SHALL be hard-deleted. The client enforces this.

#### Scenario: Archiving #music
- **WHEN** the admin archives `#music`
- **THEN** `#music` leaves every Channels list, a joined user sees it read-only among
  closed chats, and its messages stay

### Requirement: Channel posts carry the channel id
A channel post SHALL be an `APPLICATION` envelope in the channels group. Its
encrypted `Content.channel_id` SHALL name the channel, and its `Envelope.channel_id`
SHALL carry the same 16 bytes in clear. The server SHALL reject an envelope with
`REJECTION_REASON_MALFORMED` when it carries a `channel_id` that is not 16 bytes, a
`channel_id` outside the channels group or on a non-`APPLICATION` envelope, or no
`channel_id` on a non-`silent` channels-group `APPLICATION`. The client SHALL file a
post under the channel its encrypted `Content.channel_id` names, and SHALL ignore the
clear tag for that. It SHALL keep a post for a channel it does not yet know until the
directory names it. Admin deletes in a channel SHALL follow the lobby's rule. The
server and the client enforce this.

#### Scenario: Alice posts in #music
- **WHEN** Alice sends "new album out" in `#music`
- **THEN** the envelope's `channel_id` and the encrypted `Content.channel_id` both
  name `#music`, and Bob's core files it under `#music`

#### Scenario: A tag outside the channels group
- **WHEN** Bob's phone sends a lobby envelope with a `channel_id`
- **THEN** the server rejects it with `REJECTION_REASON_MALFORMED`

#### Scenario: A forged tag
- **WHEN** an envelope's clear `channel_id` names `#music` but its encrypted
  `Content.channel_id` names `#films`
- **THEN** the client shows the post in `#films`

### Requirement: Browse and read without joining
The core SHALL list every channel it knows that is not archived, with its name,
whether the user joined it and its newest message time. The app SHALL show these in a
Channels list that is reached from the chat list, with `#lobby` first. Opening any
listed channel SHALL show its full local history, whether or not the user joined it.
The client enforces this.

#### Scenario: Bob reads #music without joining
- **WHEN** Bob has not joined `#music` and opens it from the Channels list
- **THEN** he sees its messages and a Join button

### Requirement: Join and leave a channel
Joining or leaving a channel SHALL call `Prefs.SetChannelSubscription{channel_id,
subscribed}`. The server SHALL record the channel in the caller's user's private
subscription set, or remove it. It SHALL reject the call with `PERMISSION_DENIED`
unless the caller's user has a device in the channels group, with
`INVALID_ARGUMENT` for a `channel_id` that is not 16 bytes, and with
`RESOURCE_EXHAUSTED` past `MAX_CHANNELS` subscriptions. The call SHALL be
idempotent. On every connect, the server SHALL send the set to each of that user's
devices in `MutePrefs.subscribed_channel_ids`. A device SHALL take that set as the
truth for which channels the user joined. Leaving SHALL keep the channel's history.
The server and the client enforce this.

#### Scenario: Bob joins #music on his phone
- **WHEN** Bob taps Join in `#music` on his phone
- **THEN** his phone calls `Prefs.SetChannelSubscription` with `subscribed = true`, and
  his tablet shows `#music` as joined after its next connect

#### Scenario: Not in the channels group
- **WHEN** a device of a user with no channels-group device calls
  `Prefs.SetChannelSubscription`
- **THEN** the server rejects it with `PERMISSION_DENIED`

### Requirement: Posting joins you
When a user who has not joined a channel posts in it, the core SHALL join the channel
for that user (Join and leave a channel) as it queues the post. The client enforces
this.

#### Scenario: Bob replies in #music
- **WHEN** Bob, not joined, sends a message in `#music`
- **THEN** `#music` becomes joined for Bob and shows in his chat list

### Requirement: Only subscribers are woken
The server SHALL count a channel post toward a device's wake push and catch-up
backlog only when that device's user subscribes to the post's `channel_id`, and the
existing mute rules still apply. A channels-group `APPLICATION` envelope without a
`channel_id` is `silent` and SHALL never wake anyone. The wake payload SHALL stay
unchanged. It SHALL never carry a channel id. The server enforces this.

#### Scenario: Bob is not woken by #music
- **WHEN** Alice posts in `#music` and Bob, offline, has not joined it
- **THEN** the post is queued for Bob's phone and sends it no wake push

#### Scenario: Carol is woken by #music
- **WHEN** Alice posts in `#music` and Carol, offline, has joined it
- **THEN** Carol's phone gets the usual content-free wake push

### Requirement: Unjoined channels never count
A channel the user has not joined SHALL NOT count toward any unread total, the app
badge, the notification summary or in-app notifications. A joined channel SHALL count
like any chat under the one unread rule. A channel that is joined but archived SHALL
count as a closed chat does. The client enforces this.

#### Scenario: Unjoined posts do not raise the badge
- **WHEN** ten posts arrive in `#music`, which Bob has not joined
- **THEN** Bob's badge and unread total are unchanged

### Requirement: Joined channels in the chat list
`chats()` SHALL include each joined channel as a chat of kind channel, carrying its
name and whether it is archived. Clients SHALL show it as `#name`. A channel row
SHALL offer Leave and no per-chat mute, because leaving is how a user silences a
channel. Admin devices SHALL also offer Archive. The client enforces this.

#### Scenario: Leaving from the chat list
- **WHEN** Carol leaves `#music` from its row
- **THEN** the row leaves her chat list and `#music` stays in her Channels list as not
  joined

### Requirement: The lobby is the first channel
Clients SHALL show the lobby as `#lobby`, first in both the chat list and the
Channels list. It SHALL always be joined and SHALL offer no Leave; mute still
applies. The lobby stays its own MLS group and is never part of the channels group.
The client enforces this.

#### Scenario: #lobby cannot be left
- **WHEN** Bob opens `#lobby`'s menu
- **THEN** he sees Mute and no Leave

### Requirement: Games in a channel
Clients SHALL offer games in a channel that is not archived, when the server names a
referee and reports `GetSelfResponse.channel_games`. Every game event of a channel's
game SHALL go into the channels group's hidden game group, `silent`, with the encrypted
`Content.channel_id` naming the channel and `Envelope.channel_id` empty. A client SHALL
file the event, its card and its result under that channel only, and SHALL drop an event
in that game group whose `Content.channel_id` is missing or malformed. The referee sees
the opaque channel id, never the channel's name; the server sees neither. The server
enforces that no channel id rides in clear outside the channels group; the client
enforces the rest.

#### Scenario: A game in #music
- **WHEN** Alice starts a game in `#music` and Bob, who reads `#music`, takes the seat
- **THEN** the card, the board and the result show in `#music` on every device and in
  no other channel, and not in `#lobby`

#### Scenario: An event without a channel
- **WHEN** a modified client sends a `GameStart` with no `Content.channel_id` into the
  channels group's game group
- **THEN** every client drops it and no chat shows a game

#### Scenario: An older server
- **WHEN** the server does not report `channel_games`
- **THEN** the app offers no "Game" item in a channel, and games elsewhere work as before

### Requirement: Channel games have open seats only
A game in a channel SHALL name no player but its starter; every other seat SHALL be
open. The core SHALL refuse to start a channel game with invitees, and clients SHALL
ignore a received channel `GameStart` that names anyone else, because no device knows
who has joined a channel. Any member with games on may claim a seat. The client enforces
this.

#### Scenario: Alice sets up a channel game
- **WHEN** Alice opens "New game" in `#music`
- **THEN** she picks the board, the number of open seats and the move clock, and sees no
  list of people

#### Scenario: Carol, who never joined, is left alone
- **WHEN** Alice starts a game in `#music` and Carol has not joined `#music`
- **THEN** Carol gets no push, no in-app notification and no unread count from it

### Requirement: Playing joins the channel
Starting a game in a channel, or claiming a seat in one, SHALL join the user to that
channel, as posting does. Watching a game SHALL NOT. The client enforces this.

#### Scenario: Bob takes a seat
- **WHEN** Bob has not joined `#music`, opens it from the Channels list and claims a seat
- **THEN** he is joined to `#music` and it shows in his chat list

### Requirement: Leaving a channel resigns its games
Leaving a channel SHALL first resign every unfinished game of the user in it, after a
confirmation that says so, because a channel has no mute and leaving is how a user
silences it. The client enforces this.

#### Scenario: Bob leaves mid-game
- **WHEN** Bob leaves `#music` while playing Alice there and confirms
- **THEN** his device sends `GameResign`, Alice wins, and Bob gets no further push from
  that game

### Requirement: Archiving a channel voids its unfinished games
Clients SHALL end void every game still unfinished in a channel when they apply the
`ChannelDirectory` that archives it: no winner and no loser, shown as "Cancelled". A
client SHALL ignore later events of a game in an archived channel, and SHALL send none.
A finished game keeps its result. The client enforces this.

#### Scenario: The admin archives #music mid-game
- **WHEN** the admin archives `#music` while Alice and Bob are playing there
- **THEN** both see the game as "Cancelled" and the referee records no result for it

