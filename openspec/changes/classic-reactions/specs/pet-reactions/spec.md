## MODIFIED Requirements

### Requirement: React with a pet pose
A user SHALL be able to react to a message with one of the seven classic chat
reactions as a pose of their pet: thumbs up, heart, laughing, surprised, sad, praying hands
and angry. The client SHALL send `Content.reaction` naming the target by its sender
device and `msg_id`, with a `ReactionPose`, in the target's own chat. It SHALL work in the
lobby, named groups, channels and DMs, on text, image, card, voice and video messages, the
user's own included. The core SHALL refuse a reaction to a game card, a deleted message, a
message the server has not accepted, and any message in a closed chat or archived channel.
The client enforces this.

#### Scenario: Bob reacts to Alice's text
- **WHEN** Bob picks thumbs up on Alice's "We got the tickets!" in the group "Trip"
- **THEN** his core sends a `Content.reaction` with `REACTION_POSE_THUMBS_UP` naming that message,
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
- **WHEN** Bob reacted with a thumbs up and then picks the heart on the same message
- **THEN** Alice sees only the heart from Bob

#### Scenario: Removing
- **WHEN** Bob picks the pose he already has on the message
- **THEN** his core sends `REACTION_POSE_UNSPECIFIED` and nobody sees a reaction from him

#### Scenario: Two devices
- **WHEN** Bob reacts with a thumbs up on his phone and later with sad on his tablet
- **THEN** every device shows one reaction from Bob, sad

### Requirement: The reactor's own pet
A reaction SHALL be drawn with the species of the reactor's own pet, taken from their
stored `Profile`. The message SHALL carry no species, name, band or other pet state, and the
client SHALL offer the same seven poses whatever the pet's live state and whether or not
the user shares it. When the species is not known, the client SHALL show a neutral mark in
its place. The client enforces this.

#### Scenario: Different pets
- **WHEN** Bob, who has a raccoon, and Carol, who has an axolotl, both react laughing
- **THEN** Alice sees a laughing raccoon and a laughing axolotl under the message

#### Scenario: Sharing is off
- **WHEN** Bob does not share his pet, it is hungry, and he reacts laughing
- **THEN** Alice sees a laughing raccoon and learns nothing about its real state

### Requirement: Reaction art comes from the core
The core SHALL provide one still 32x32 frame per species and pose in the species' existing
palette, drawn for reactions only: a close-up of the pet's face with the classic sign, which
is a raised thumb, a heart, tears of joy, an open mouth with wide eyes, a tear with a frown,
praying hands, or lowered brows with a frown. No reaction frame SHALL be a `PetAnimation`.
The client enforces this.

#### Scenario: Every pose for every species
- **WHEN** Alice's app asks for the art of the seven poses of the raccoon, axolotl and canary
- **THEN** the core returns for each one frame of 1,024 palette indices, no two of them the
  same and none of them a frame of the live pet

### Requirement: Order and deletion
The core SHALL keep a reaction whose target it does not hold and show it if the target
arrives later. When a message is deleted the core SHALL drop its reactions, and SHALL NOT
show one that arrives after the delete. Removing a chat SHALL remove its reactions. A
reaction whose pose the client does not know, or whose pose has left the set
(`REACTION_POSE_YAY`, `REACTION_POSE_HMM`, `REACTION_POSE_ARGH`, `REACTION_POSE_ZZZ`), SHALL
be kept and not shown, and a malformed one SHALL be ignored. The client enforces this.

#### Scenario: Deleted message
- **WHEN** Alice deletes a DM message that Bob reacted to
- **THEN** both apps show the tombstone with no reactions

#### Scenario: Reaction before its message
- **WHEN** Alice's new laptop receives Bob's live reaction before the history that holds the
  message
- **THEN** the reaction shows once the message arrives

#### Scenario: A pose that left the set
- **WHEN** Bob reacted with `REACTION_POSE_ZZZ` before the set changed and Alice updates
- **THEN** her app shows no reaction from Bob, and shows the heart once he picks it

### Requirement: Picking and showing reactions
The app SHALL show the seven poses, drawn with the user's own pet and without any text, at
the top of a message's long-press sheet when the message can be reacted to, with the user's
current pose marked.
Under a message it SHALL show the reactions at rest, grouped: the same pose from the same
species is one pet with the number of people beside it, with no background behind it. Groups
show oldest first, at most five and then "+N" for the people in the others, with the user's
own group marked and always among the five. Tapping them SHALL list each person's name and pet,
with the pose as a picture only. The poses' names SHALL be for screen readers only: on each
pose in the picker, on each group with the people's names, and on each row of the list. The app
enforces this.

#### Scenario: Alice picks the heart
- **WHEN** Alice long-presses Bob's message and taps the heart
- **THEN** the sheet closes and her pet with a heart shows under the message, marked as hers

#### Scenario: Many reactions
- **WHEN** eight people reacted to a message in seven different groups, the first with two people
- **THEN** five groups and "+2" show, and tapping them lists all eight

#### Scenario: The same pet and pose
- **WHEN** Alice and Bob, who both have a raccoon, and Carol, who has a canary, react with a thumbs up
- **THEN** one raccoon with "2" and one canary with "1" show

#### Scenario: Her own came sixth
- **WHEN** five other groups were there before Alice's
- **THEN** the first four, her own and "+1" show

#### Scenario: Names stay as typed
- **WHEN** the theme is Bouncy Balls and Bob's display name is "Bobby"
- **THEN** the list shows "Bobby" as typed

#### Scenario: No words
- **WHEN** Alice opens the long-press sheet, and then the list of who reacted
- **THEN** no pose is named in text in either, and a screen reader reads "Thumbs up" on the
  first pose
