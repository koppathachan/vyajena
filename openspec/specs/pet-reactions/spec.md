# pet-reactions Specification

## Purpose
Reactions to messages drawn as the reactor's own pet: sending, storing and showing them,
their poses and their privacy.
## Requirements
### Requirement: React with a pet pose
A user SHALL be able to react to a message with one of seven poses: Love, Yay, Haha, Aww,
Hmm, Argh and Zzz. The client SHALL send `Content.reaction` naming the target by its sender
device and `msg_id`, with a `ReactionPose`, in the target's own chat. It SHALL work in the
lobby, named groups, channels and DMs, on text, image, card, voice and video messages, the
user's own included. The core SHALL refuse a reaction to a game card, a deleted message, a
message the server has not accepted, and any message in a closed chat or archived channel.
The client enforces this.

#### Scenario: Bob reacts to Alice's text
- **WHEN** Bob picks Yay on Alice's "We got the tickets!" in the group "Trip"
- **THEN** his core sends a `Content.reaction` with `REACTION_POSE_YAY` naming that message,
  and Alice and Carol see Bob's reaction on it

#### Scenario: Not on a game card
- **WHEN** Bob's app asks the core to react to a game card
- **THEN** the core refuses and sends nothing

#### Scenario: Not in a closed DM
- **WHEN** Bob reacts to a message in a DM that is closed
- **THEN** the core refuses with `ChatClosed` and sends nothing

### Requirement: One reaction per person
A user SHALL have at most one reaction on a message, across all their devices: the one with
the highest `server_seq`. A new pose SHALL replace the old one, and a reaction with
`REACTION_POSE_UNSPECIFIED` SHALL remove it. The user's own reaction SHALL show at once
while it is being sent, and SHALL go back to the last accepted one if sending fails. The
client enforces this.

#### Scenario: Changing the pose
- **WHEN** Bob reacted with Yay and then picks Love on the same message
- **THEN** Alice sees only Love from Bob

#### Scenario: Removing
- **WHEN** Bob picks the pose he already has on the message
- **THEN** his core sends `REACTION_POSE_UNSPECIFIED` and nobody sees a reaction from him

#### Scenario: Two devices
- **WHEN** Bob reacts with Yay on his phone and later with Hmm on his tablet
- **THEN** every device shows one reaction from Bob, Hmm

### Requirement: The reactor's own pet
A reaction SHALL be drawn with the species of the reactor's own pet, taken from their
stored `Profile`. The message SHALL carry no species, name, band or other pet state, and the
client SHALL offer the same seven poses whatever the pet's live state and whether or not
the user shares it. When the species is not known, the client SHALL show a neutral mark in
its place. The client enforces this.

#### Scenario: Different pets
- **WHEN** Bob, who has a raccoon, and Carol, who has an axolotl, both react with Yay
- **THEN** Alice sees a happy raccoon and a happy axolotl under the message

#### Scenario: Sharing is off
- **WHEN** Bob does not share his pet, it is hungry, and he reacts with Yay
- **THEN** Alice sees a happy raccoon and learns nothing about its real state

### Requirement: Reaction art comes from the core
The core SHALL provide one still 32x32 frame per species and pose in the species' existing
palette: Yay from `happy`, Haha from `overfed`, Aww from `hungry`, Hmm from `weak`, Argh
from `critical` and Zzz from `sleeping`, each the first frame, and Love from its own `love`
frame, the happy pet with a heart. Love SHALL NOT be a `PetAnimation`. The client enforces
this.

#### Scenario: Love for every species
- **WHEN** Alice's app asks for the Love art of the raccoon, axolotl and canary
- **THEN** the core returns for each one frame of 1,024 palette indices that differs from
  that species' happy frame

### Requirement: Reactions are quiet
A reaction SHALL NOT alert anyone. The sender SHALL set `Envelope.silent`, and in the
channels group SHALL leave `Envelope.channel_id` empty and carry the channel only inside the
encrypted `Content`. A receiving client SHALL NOT raise a notification or sound for it,
count it as unread, or move the chat in the chat list. Reacting SHALL NOT feed the pet and
SHALL NOT join a channel. The client enforces this; the server already sends no wake push
for a `silent` envelope.

#### Scenario: Offline author
- **WHEN** Bob reacts to a message while Alice's phone is offline
- **THEN** the server sends Alice's phone no wake push, and the reaction shows on its next
  connect with no unread count

#### Scenario: A channel stays unnamed
- **WHEN** Carol reacts to a post in `#music`
- **THEN** her envelope is `silent` with an empty `channel_id`, and Bob's core shows the
  reaction on the post in `#music`

### Requirement: Reactions stay end-to-end encrypted
The pose and the target SHALL travel only inside the encrypted `Content`, in an envelope
padded like every other application message. The server SHALL learn neither that the message
is a reaction, nor its target, nor its pose. The client enforces this.

#### Scenario: Same size as a short text
- **WHEN** Bob reacts with Love, and Carol sends "ok"
- **THEN** both envelopes carry a 256-byte encrypted content, and Bob's names no target

### Requirement: Older apps show nothing
A client that predates reactions SHALL show no placeholder, unread count or alert for one:
the sender SHALL set the body to an empty `ChannelDirectory` (message-content: Inner content
format). On the update that adds reactions, the client SHALL read the reactions it had
stored without knowing them and show them. The client enforces this.

#### Scenario: Reaction to an older app
- **WHEN** Bob reacts and Carol's app predates reactions
- **THEN** the content decodes there as a `ChannelDirectory` with no entries, which her
  history does not show

#### Scenario: After the update
- **WHEN** Carol updates her app and opens the chat
- **THEN** Bob's reaction shows on the message

### Requirement: Order and deletion
The core SHALL keep a reaction whose target it does not hold and show it if the target
arrives later. When a message is deleted the core SHALL drop its reactions, and SHALL NOT
show one that arrives after the delete. Removing a chat SHALL remove its reactions. A
reaction whose pose the client does not know SHALL be kept and not shown, and a malformed
one SHALL be ignored. The client enforces this.

#### Scenario: Deleted message
- **WHEN** Alice deletes a DM message that Bob reacted to
- **THEN** both apps show the tombstone with no reactions

#### Scenario: Reaction before its message
- **WHEN** Alice's new laptop receives Bob's live reaction before the history that holds the
  message
- **THEN** the reaction shows once the message arrives

### Requirement: Reactions reach a new device
A device that answers a `HistoryRequest` SHALL include, with each chat's messages, the
reaction that counts for each user and message. The joining device SHALL apply them as
received ones. The client enforces this.

#### Scenario: A new laptop
- **WHEN** Alice links a laptop and her phone answers its history request
- **THEN** the laptop shows the same reactions as the phone

### Requirement: Blocked users' reactions are hidden
The client SHALL hide the reactions of a user this device has blocked, and SHALL show them
again after an unblock. The client enforces this.

#### Scenario: Alice blocks Mallory
- **WHEN** Mallory reacted to a message and Alice blocks Mallory
- **THEN** Alice no longer sees that reaction, and Bob still does

### Requirement: Picking and showing reactions
The app SHALL show the seven poses, drawn with the user's own pet, at the top of a message's
long-press sheet when the message can be reacted to, with the user's current pose marked.
Under a message it SHALL show the reactions at rest, grouped: the same pose from the same
species is one pet with the number of people beside it, with no background behind it. Groups
show oldest first, at most five and then "+N" for the people in the others, with the user's
own group marked and always among the five. Tapping them SHALL list each person's name, pet
and pose. Each group SHALL have a screen-reader label naming the people and the pose. The app
enforces this.

#### Scenario: Alice picks Love
- **WHEN** Alice long-presses Bob's message and taps Love
- **THEN** the sheet closes and her pet with a heart shows under the message, marked as hers

#### Scenario: Many reactions
- **WHEN** eight people reacted to a message in seven different groups, the first with two people
- **THEN** five groups and "+2" show, and tapping them lists all eight

#### Scenario: The same pet and pose
- **WHEN** Alice and Bob, who both have a raccoon, and Carol, who has a canary, react with Yay
- **THEN** one raccoon with "2" and one canary with "1" show

#### Scenario: Her own came sixth
- **WHEN** five other groups were there before Alice's
- **THEN** the first four, her own and "+1" show

#### Scenario: Names stay as typed
- **WHEN** the theme is Bouncy Balls and Bob's display name is "Bobby"
- **THEN** the list shows "Bobby" as typed

