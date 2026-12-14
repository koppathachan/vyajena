## Why

vyajena2 has exactly one client today: the Flutter app, driving the Rust device
core (`client::Client`) through `flutter_rust_bridge`. Everything a client needs
already lives behind that one async API and its single ordered `Event` stream —
the core docs themselves anticipate "the terminal client now, Flutter through
`flutter_rust_bridge` later" (client/src/lib.rs). But there is no way to drive
the core **without a phone and a GUI**:

- End-to-end scenarios (two users exchanging a DM, an admin inviting and removing
  a member, a device linking and backfilling history) can only be exercised by
  the core's own in-process integration tests or by hand on simulators. There is
  no scriptable harness an owner or CI can point at a server to say "register as
  Bob, join, send this, assert you received that".
- There is no terminal chat client for the owner to poke a running server, read
  the lobby, or sanity-check a change during development.

Both are testing/development tooling, not shipped product. Both are thin: the
core does all of MLS, membership, transport, storage and keys; a client only
opens a `Client`, calls its methods, and consumes its `Event`s — the same job the
bridge does for Flutter.

## Owner decisions (2026-12-07)

The owner resolved the three scope questions before building (all the
recommended option):

1. **Feature scope: focused MVP.** Register-from-invite and device linking;
   membership in the lobby, admin-created named groups and DMs; **text and image**
   send/receive; history and member listing. Audio, video, stickers, the activity
   pet, the verified-identity challenge flow, mute/presence and moderation are
   **out of scope** for v1 of these clients (the core keeps them; the clients do
   not surface them yet).
2. **Bot shape: scriptable CLI + library.** A `bot` crate that is a reusable
   driver **library** plus a **binary** that runs a line-oriented script of
   commands (register, link, invite, join, open a DM, send, wait for an event,
   assert) against a server. Usable by hand, in CI, and as an end-to-end test
   driver.
3. **Server story: both.** The clients' own tests reuse the core's in-process
   harness (`client/tests/support`: the real `server` crate in-process behind a
   test relay, a temp dir, a manual clock and a bootstrap invite). For manual
   runs, a throwaway `server --config <toml>` in a git-ignored directory, with its
   first-start bootstrap invite handed to the client. **Never** `server/local.toml`
   and **never** the real relay/host server.

## What Changes

- **New capability `native-clients`** (this spec): two new workspace members,
  `bot/` and `tui/`, each built directly on the `client` crate's public API —
  never on `bridge/` (Flutter glue) and never reimplementing MLS, membership or
  transport.
- **`bot/` — a headless, scriptable driver.** A library exposing a small
  command/driver type over `client::Client`, and a binary `vyajena-bot` that reads
  a line script (from a file or stdin) and runs it: open a device at a data
  directory, register from an invite or link to an existing user, do admin actions
  (invite/add/remove/create-group), open a DM, send text and images, and
  `wait`/`expect` on the event stream so a script can block until a message
  arrives and assert on it. Its integration tests (`bot/tests/`) drive two or more
  bots through the in-process server and are the first real multi-client E2E
  harness. Invites are written and read in the base64url **text** form the server
  logs and an admin pastes; `register` accepts either that text or the raw payload
  bytes, so the same invite the app shares works at the CLI.
- **`tui/` — a terminal chat client.** A ratatui full-screen client: a chat list
  (lobby, named groups, DMs), a scrollable conversation pane, a text composer, a
  connection-status line, and the admin/onboarding commands needed to get into a
  group. Receive is live off the `Event` stream. Layout and command set crib the
  prior project's TUI; the stack underneath is vyajena2's core.
- **A documented throwaway-server workflow** and a tiny helper so an owner can
  bring up a local server, grab its bootstrap invite, and drive both clients
  against it without touching `local.toml` or the deployment.

Both clients are additive: no `.proto` file changes, no change to any invariant,
and no change to `client`, `server`, `protocol` or `bridge`. This proposal
resolves **no** open architecture decision and touches **no** proto file; it only
consumes the core's existing public API.

## Impact

- Affected specs: **ADDED** `native-clients`.
- Affected code: new `bot/` and `tui/` crates; `Cargo.toml` workspace `members`;
  `.gitignore` for the throwaway server dir. No existing crate changes.
- Risk: low. The clients are pure consumers of a stable public API; the only way
  they can break an invariant is by storing or logging decrypted content, which
  the spec forbids and tests check.
