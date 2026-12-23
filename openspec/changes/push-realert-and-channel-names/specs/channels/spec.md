## MODIFIED Requirements

### Requirement: Admin creates a channel
Only an admin device SHALL create a channel. It SHALL pick a random 16-byte
`channel_id` and a name of 1 to `MAX_CHANNEL_NAME_CHARS` characters, using lowercase
letters, digits and `-`, unique among the channels it knows that are not archived, and
not `lobby`. An archived channel SHALL NOT block its name: the new channel gets its
own random `channel_id` and starts empty, and the archived one stays archived,
read-only and with its history. Clients SHALL tell channels apart by `channel_id`,
never by name. It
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

#### Scenario: An archived name is used again
- **WHEN** the admin archives `#music`, which Alice had joined, and creates a channel
  named `music`
- **THEN** the core creates it with a new `channel_id`, Alice's device lists the old
  `#music` as archived with its messages and the new one as not joined and empty, and
  a post in the new one is filed only there

#### Scenario: The reused name is taken again
- **WHEN** the admin then creates another channel named `music`
- **THEN** the core refuses it with `ChannelExists`
