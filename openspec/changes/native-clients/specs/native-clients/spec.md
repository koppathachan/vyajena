## ADDED Requirements

### Requirement: Native clients are thin consumers of the device core
Both native clients (`bot`, `tui`) SHALL be built on the `client` crate's public
API (`client::Client` and its `Event` stream) and SHALL NOT depend on `bridge`,
re-implement MLS, membership, transport, storage or key handling, or change any
`.proto` file. Every protocol behaviour (epoch rules, commit authority,
certificate checks, pinned TLS) is the core's; a client only calls the core and
reacts to its events.

#### Scenario: A client crate depends only on the core
- **WHEN** the `bot` or `tui` crate's manifest is inspected
- **THEN** it has a path dependency on `client` and none on `bridge`, and its code
  names no OpenMLS or protobuf type

#### Scenario: Protocol work is left to the core
- **WHEN** a bot adds a user or sends a message
- **THEN** it calls `Client::add_user` / `Client::send_text` and performs no MLS,
  signing or wire framing of its own

### Requirement: Clients store keys in an explicit 0600 key file, never silently
A native client SHALL keep its keys in the core's opt-in 0600 key file
(`keystore::file::KeyFileOptIn`) under a data directory the operator names
explicitly (a `--data-dir` argument), and SHALL NOT create keys in a default or
implicit location. Tests SHALL use an in-memory key store. The client enforces
this by passing the chosen key store to `ClientConfig`; the core still owns the
keys.

#### Scenario: Bot opens a device at an explicit data directory
- **WHEN** the bot script runs `open ./bot-data`
- **THEN** the core's key file is created under `./bot-data` with mode 0600 and no
  key is written anywhere else

#### Scenario: Running without a data directory is refused
- **WHEN** a client binary is started with no data directory
- **THEN** it exits with an error rather than inventing a key location

### Requirement: A bot registers from an invite and links further devices
The bot SHALL register a first device from an invite payload
(`Client::register`), and SHALL link an additional device of the same user with
`Client::link_request` on the new device, `Client::approve_link` on the identity
device, and `Client::complete_link` on the new device. The admin bot creates the
invite with `Client::create_invite` and shares its `InviteInfo.payload`. A client
SHALL write and accept the invite in the base64url **text** form the server logs
and an admin pastes, and `register` SHALL accept either that text form or the raw
payload bytes.

#### Scenario: Admin invites and Bob registers
- **WHEN** the admin bot runs `invite bob` and Bob's bot runs `register` with that
  payload
- **THEN** Bob's device is registered as `bob@chat` and `whoami` reports it is not
  the admin

#### Scenario: Register accepts the shareable text invite
- **WHEN** a client is given an invite in the base64url text form the server logs
  or an admin shares
- **THEN** `register` decodes it to the same `InvitePayload` as the raw bytes and
  registers the device, and a raw-bytes invite still registers unchanged

#### Scenario: A second device links to an existing user
- **WHEN** Bob's first bot `approve-link`s the request printed by Bob's second bot,
  which then `complete-link`s
- **THEN** the second device joins as the same user `bob@chat`

### Requirement: An admin bot drives lobby and named-group membership
The admin bot SHALL create the group (`Client::create_group`), add and remove
users in the lobby (`Client::add_user`, `Client::remove_user`), and create named
groups and manage their members (`Client::create_named_group`,
`Client::add_to_group`, `Client::remove_from_group`). A non-admin bot that
attempts an admin action SHALL surface the core's `NotAdmin` error, which the core
enforces.

#### Scenario: Admin adds Bob to the lobby
- **WHEN** the admin bot runs `add-user bob@chat` after Bob has started and
  uploaded KeyPackages
- **THEN** a `MembersChanged` event names Bob's device and `members` lists Bob

#### Scenario: A non-admin bot cannot add a user
- **WHEN** Bob's bot runs `add-user carol@chat`
- **THEN** it fails with the core's `NotAdmin` error and a non-zero exit

### Requirement: Bots exchange text in the lobby, named groups and DMs
A bot SHALL send text to the lobby (`Client::send_text`), to a named group or a
DM by chat id (`Client::send_message_in`), and SHALL open a DM with another user
by `Client::open_dm`. A receiving bot SHALL observe the message as an
`Event::Message` on its event stream and be able to print it from
`Client::history` / `history_in`.

#### Scenario: Lobby round-trip between two bots
- **WHEN** the admin bot runs `send hello bob` and Bob's bot `wait message` then
  `expect hello bob`
- **THEN** Bob's bot receives an `Event::Message` whose text contains "hello bob"
  and exits zero

#### Scenario: DM round-trip
- **WHEN** Bob's bot `open-dm akira@chat` and sends into that chat, and the admin
  bot waits on its stream
- **THEN** the admin bot receives the DM message and its `chats` lists a DM with
  `bob@chat`

### Requirement: Bots send and receive images as the core does
A bot SHALL send an image from a file (`Client::send_image` /
`Client::send_image_in`) and a receiving bot SHALL download it with
`Client::download_image`, writing the decrypted bytes to a path the script names.
The bot SHALL NOT transform image bytes itself; the core owns the image pipeline.

#### Scenario: Image round-trip between two bots
- **WHEN** the admin bot runs `send-image photo.webp a caption` and Bob's bot waits
  for the message and downloads it
- **THEN** Bob's bot receives an image `Event::Message` carrying the caption and
  writes back decrypted bytes that decode as an image

### Requirement: A bot script can wait on and assert about events
The bot binary SHALL provide a `wait` command that blocks until a named event
(a message, a connection change, a join, a membership change) arrives on the
core's `Event` stream or a timeout elapses, and an `expect` command that asserts
the most recently waited message contains a given substring. A failed `expect`, a
`wait` timeout, or any core error SHALL make the bot process exit non-zero so a
caller (CI) reads success from the exit code.

#### Scenario: Timeout fails the script
- **WHEN** a bot runs `wait message --timeout 1` and no message arrives
- **THEN** the process exits non-zero with a timeout error

#### Scenario: A mismatched expect fails the script
- **WHEN** a bot waits a message carrying "hi" and runs `expect goodbye`
- **THEN** the process exits non-zero

### Requirement: Clients never store or log decrypted content
A native client SHALL NOT persist decrypted message text or media to any file of
its own, and SHALL NOT write message content to its logs; it emits only ids,
event kinds and sizes through `tracing`, as the core does. The bot MAY print
decrypted text to stdout only when a script explicitly asks (`history`, `expect`),
and the TUI MAY render it on screen; neither keeps a content sidecar.

#### Scenario: A bot run leaves no plaintext on disk
- **WHEN** a bot registers, sends and receives messages, then exits
- **THEN** its data directory holds only the core's database, media cache and key
  file, and no client-written file of message text

#### Scenario: Logs carry no content
- **WHEN** a client runs with logging enabled
- **THEN** its log lines contain ids, event kinds and sizes but no message text or
  media bytes

### Requirement: The TUI shows the chat list and a live conversation
The TUI SHALL render a chat list (the lobby, named groups and DMs from
`Client::chats`), a scrollable conversation pane for the selected chat
(`Client::history_in`), a text composer that sends on submit
(`Client::send_message_in`), and a status line showing this device's signed-in
identity and reflecting `Event::Connection`. Incoming `Event::Message`s for the
selected chat SHALL appear live without a manual refresh.

#### Scenario: TUI receives a message a bot sent
- **WHEN** a bot sends a lobby message while the TUI is connected with the lobby
  selected
- **THEN** the TUI appends the message to the conversation pane live

#### Scenario: TUI sends a message a bot receives
- **WHEN** the TUI operator types text and submits it in the lobby
- **THEN** a bot in the same lobby receives the matching `Event::Message`

### Requirement: Clients run against an in-process server in tests and a throwaway server by hand
The clients' automated tests SHALL run against the real `server` crate in-process
via `client/tests/support` (a test relay, a temporary directory, a manual clock
and the bootstrap invite), and SHALL NOT start a server from `server/local.toml`
or connect to the deployed relay/host server. For manual runs the clients SHALL
support a throwaway server started with the real binary against a git-ignored data
directory, using its first-start bootstrap invite.

#### Scenario: Bot tests use the in-process harness
- **WHEN** `cargo test -p bot` runs
- **THEN** each test starts a `TestServer` in-process and drives bots against it,
  starting no external server process

#### Scenario: Manual run uses a throwaway directory
- **WHEN** an operator follows the crate README to run a local server
- **THEN** the server's database and keys land under a git-ignored directory and
  its bootstrap invite is used, leaving `server/local.toml` and the deployment
  untouched
