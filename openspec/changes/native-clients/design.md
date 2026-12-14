# Design: native-clients

Two new workspace members — `bot/` (headless, scriptable) and `tui/` (terminal
chat) — built directly on `client::Client`. This is the same job `bridge/` does
for Flutter, so the design mirrors it: open a `Client`, forward to its async
methods, consume its one ordered `Event` stream. No MLS, membership, transport,
storage or key logic is re-implemented here, and no `.proto` changes.

## Core API surface the clients need (explored 2026-12-07)

All from the `client` crate's public API (`client/src/{client,events,keystore}.rs`):

- **Open / identity:** `Client::open(ClientConfig)`, `ClientConfig::new(data_dir,
  Arc<dyn KeyStore>)`, `.with_clock`, `.with_media_dir`; `take_events() ->
  EventStream`; `user_id()`, `device_id()`, `is_admin()`, `holds_identity_key()`.
- **Signup / link:** `register(&[u8])`, `register_paper(addr,&UserId,code,
  fingerprint)`, `link_request() -> Vec<u8>`, `approve_link(&[u8]) -> Vec<u8>`,
  `complete_link(&[u8]) -> UserId`.
- **Run:** `start()`, `stop()`, `is_connected()`, `reconnect_now()`.
- **Admin / membership:** `create_group()`, `add_user(&UserId)`,
  `remove_user(&UserId)`, `create_invite(username) -> InviteInfo`,
  `list_invites()`, `revoke_invite(code)`, `create_named_group(name, members)`,
  `add_to_group(ChatId,&UserId)`, `remove_from_group(ChatId,&UserId)`.
- **Chats / messaging:** `chats() -> Vec<Chat>`, `open_dm(&UserId) -> ChatId`,
  `send_text(&str) -> MessageId` (lobby), `send_message_in(ChatId, text, reply,
  mentions)`, `history(limit)`, `history_in(ChatId, limit)`, `members()`,
  `group_members(ChatId)`, `mark_chat_read(ChatId)`, `display_name(&UserId)`.
- **Images:** `send_image(bytes, caption)` / `send_image_in(ChatId, bytes,
  caption, reply)`, `download_image(MessageId) -> Vec<u8>`,
  `cached_image(MessageId)`.
- **Events** (`EventStream::next().await`): `Message(Message)`, `SendStatus{id,
  status}`, `ChatsChanged`, `MembersChanged{..}`, `JoinedGroup`, `Connection(
  ConnectionState)`, `Removed`, `IdentityKeyChanged`, `ServerIdentityError`, … —
  `#[non_exhaustive]`, so both clients match with a `_ => {}` arm.

`InviteInfo.payload` is the invite bytes to pass to another device's
`register`. The admin bot calls `create_invite`, hands `payload` to a joiner bot's
`register`, then `add_user` once the joiner has uploaded KeyPackages.

## Decisions

### D1: Two crates, both thin on `client`, never on `bridge`
`bot/` and `tui/` depend on `client` (path dep) only. `bridge/` is
flutter_rust_bridge glue with no logic to reuse; depending on it would pull in
frb. Each crate has no knowledge of OpenMLS or protobuf — the core's public types
(`UserId`, `ChatId`, `Message`, `Event`, …) are the whole vocabulary. This keeps
the clients honest: if a scenario needs something the core does not expose, that
is a core gap to raise, not something a client reaches around.

### D2: One change, not two
The bot and the TUI share the same thin-client-on-core pattern, the same
local-server story, and the same "never store/log content" obligation. One
capability spec keeps those shared requirements in one place; the tasks build the
bot first (it is simpler and is the test driver the TUI can lean on) then the TUI.

### D3: Key storage — a 0600 key file in the data directory
A headless bot and a dev TUI run many instances on one machine, in CI, and
without a GUI to answer a keychain prompt. The OS keychain (the app's choice) is
wrong here: it is single-profile and interactive. The core already provides the
opt-in alternative — `keystore::file::KeyFileOptIn::new(path)` (a 0600 file) via
`keystore::choose_key_store`. Each client keeps its keys in `<data_dir>/keys`
(mode 0600), created on an explicit `--data-dir` (never silently in `$HOME`). This
is exactly the "explicit user action (a command-line flag)" the core's
`KeyFileOptIn` docs require. Tests use `MemoryKeyStore`.

Consequence recorded: the key file is unencrypted-at-rest beyond its 0600 mode
(same as the core's documented opt-in file store). These are dev/test tools on a
dev machine, not the shipped phone app; the invariant that *keys never leave the
core* is unaffected (the file store is inside the core).

### D4: The bot's command protocol — a line script, library-first
The bot is a **library** (`bot::Driver` wrapping one `Client` + its `EventStream`,
with one async method per command) plus a **binary** that parses a line script and
calls the library. One line = one command; `#`-comments and blank lines ignored;
tokens are whitespace-separated with the rest-of-line as the last argument where
it is free text (e.g. `send <text...>`). Commands (MVP):

```
open <data-dir>                 open a Client at a data dir (file keystore)
register <invite-file|->        register this device from an invite payload
link-request                    print this device's link request (to a file/stdout)
approve-link <request-file>     (identity device) approve, print the approval
complete-link <approval-file>   finish linking on the new device
start | stop                    run / stop the engine
invite <username> [> file]      (admin) create an invite, write its payload
add-user <user@server>          (admin) add a user to the lobby
remove-user <user@server>       (admin) remove a user
create-group <name> [members…]  (admin) create a named group
open-dm <user@server>           open/get a DM, print its chat id
send [--chat <id>] <text…>      send text (default: lobby)
send-image [--chat <id>] <path> [caption…]   send an image file
history [--chat <id>] [n]       print the last n messages
members [--chat <id>]           print members
wait <event> [--timeout <s>]    block until an event (message|connected|joined|…)
expect <substring>              assert the most recent waited message contains text
chats                           print the chat list
whoami                          print user id / device id / admin flag
sleep <ms> | echo <text…>       test-script helpers
```

`wait`/`expect` are what make the bot a test driver: a script blocks until the
engine reports a `Message`/`Connection`/`JoinedGroup`, then asserts on it. The
binary exits non-zero on the first failed `expect`, a `wait` timeout, or any
`ClientError`, so CI reads the exit code. The exact token grammar is an
implementation detail; the spec fixes the *capabilities*, not the spelling.

### D5: The bot reads content only to print/assert; it stores nothing
The bot surfaces decrypted text (to stdout for `history`/`expect`) because that is
its whole purpose as a driver, but it keeps no content of its own: no log of
message bodies (it uses `tracing` for ids/events only, like the core), no sidecar
file of plaintext. Decrypted bytes live only in the core's store and in the one
line the bot prints when asked. This mirrors the invariant that Dart "never
stores, logs or sends" content.

### D6: TUI architecture — one `App`, an `Action` loop, core on its own task
The TUI follows the prior project's proven shape (recorded as reference only; its
chat.v1/Noise/onion stack is discarded):

- One `App` struct holds all UI state (chat list, selected chat, scroll, composer
  text, connection status, status/error line). It is rendered each frame by a pure
  `ui::draw(&App, frame)`.
- A tokio runtime owns the `Client`. The event loop `select!`s over two sources:
  terminal input (crossterm) and the core's `EventStream`. Input handlers mutate
  `App` and may return an `Action` (e.g. `SendText`, `OpenDm`, `Quit`) that the
  loop runs against the `Client`; core `Event`s are folded into `App` state.
- Keeping `Client` calls out of `App`'s input handling keeps `App` unit-testable
  (its reducer is sync and pure over `Event`/key inputs).

```mermaid
flowchart LR
  subgraph term[Terminal]
    KB[crossterm keys] --> LOOP
    LOOP -- ui::draw --> SCREEN[ratatui frame]
  end
  subgraph tui[tui crate]
    LOOP{{event loop: select!}}
    APP[(App state)]
    LOOP -- fold Event --> APP
    LOOP -- key -> Action --> APP
    APP -- render --> LOOP
  end
  subgraph core[client crate]
    CL[Client]
    EV[[EventStream]]
  end
  LOOP -- Action: send/open/start --> CL
  CL -- emits --> EV
  EV -- next().await --> LOOP
  CL <-->|pinned TLS gRPC| SRV[(server)]
```

The bot has the same two halves without the terminal: a script line becomes a
`Client` call, and `wait`/`expect` pull from the `EventStream`.

### D7: Local-server story — in-process for tests, a throwaway binary for hand runs
- **Tests** (bot/tests): reuse `client/tests/support` exactly as the core's own
  and the bridge's tests do — `TestServer::start()` runs the real `server` crate
  in-process behind a test relay, with a temp dir, a manual clock, and
  `TestServer::bootstrap` as the admin bootstrap invite. No external process, no
  ports to pick, fully parallel. This is the only server path the clients' tests
  use.
- **Manual runs:** a throwaway server started with the real binary against a
  git-ignored directory — `cargo run -p server -- --config <throwaway.toml>` whose
  `database_path`/`key_dir` point under `clients-local/` (added to `.gitignore`).
  Its first start prints a one-time bootstrap invite; the operator hands that to
  the admin client's `register`. A short `README.md` in each crate documents this.
  **Never `server/local.toml`** (that burns the owner's own local bootstrap
  invite) and never the relay/host deployment.

### D8: Scope boundary enforced by the API the clients call
The MVP boundary (D-owner-1: text + images, lobby/group/DM, membership) is kept
simply by which `Client` methods the clients call. Audio/video/sticker/pet/
verified-challenge/mute/presence/moderation methods exist on `Client` but are not
wired into either client in v1. A later change widens the surface without touching
the core.

## What "done" looks like

- `bot/` and `tui/` are workspace members; `cargo build/clippy/fmt
  --workspace` are clean (clippy `-D warnings`).
- `bot/tests/` drives at least: admin registers from bootstrap, invites + adds a
  second bot, both exchange a lobby message, a DM round-trip, an image
  round-trip, and a membership change — each a `// spec: native-clients/<slug>`
  test against the in-process server, all green.
- The TUI builds and runs against a throwaway local server: it shows the chat
  list, receives a message sent by a bot into the same lobby, and sends one back
  (verified by a bot `expect`). Its `App` reducer has unit tests.
- `openspec validate native-clients --strict` passes.
- No proto, invariant, or existing-crate changes; no content stored or logged by
  either client.
