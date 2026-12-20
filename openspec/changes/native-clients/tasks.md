No proto changes: both clients are pure consumers of the `client` crate's public
API. No spike: the core API is known and stable (explored 2026-12-07, recorded in
design.md). Tasks build the bot first (it is the test driver) then the TUI. A task
is ticked only when the tests naming its requirements pass and clippy/fmt are
clean. Build with an isolated `CARGO_TARGET_DIR` to avoid contention with the
shared external-disk target.

## 1. Workspace scaffold

- [x] 1.1 Add `bot` and `tui` to the root `Cargo.toml` `members`. Create
  `bot/Cargo.toml` and `tui/Cargo.toml` (edition/rust-version from the workspace,
  `publish = false`), each with a path dependency on `client` and **none** on
  `bridge`. `anyhow` in the binaries, `thiserror` only if a library error type is
  needed (per config.yaml conventions).
- [x] 1.2 Add the throwaway local-server directory (e.g. `clients-local/`) to
  `.gitignore`.
- [x] 1.3 `cargo build --workspace` compiles the empty crates.

## 2. Bot — driver library (`bot/src/lib.rs`)

- [x] 2.1 A `Driver` holding one `Client` and its `EventStream`, opened at an
  explicit data directory with the core's 0600 key file
  (`keystore::choose_key_store` + `KeyFileOptIn`); an in-memory key store
  constructor for tests. One async method per capability: open, register,
  link_request/approve_link/complete_link, start/stop, create_invite, add_user/
  remove_user, create_group/add_to_group/remove_from_group, open_dm, send_text/
  send_in, send_image/download_image, history/history_in, members, chats, whoami.
- [x] 2.2 Event handling: a `wait(kind, timeout)` that pulls from the
  `EventStream` until a matching `Event` (message / connected / joined /
  members-changed) or a timeout, remembering the last message for `expect`; and
  `expect(substring)` over it. No decrypted content is stored or logged (design
  D5): `tracing` carries ids/kinds/sizes only.

## 3. Bot — binary + script parser (`bot/src/main.rs`)

- [x] 3.1 Parse a line script (file or stdin): `#` comments and blank lines
  ignored, whitespace-split tokens with rest-of-line as free text where noted
  (design D4). Map each line to a `Driver` call. Refuse to run with no data
  directory (spec: explicit-0600-key-file).
- [x] 3.2 Exit codes: zero on success; non-zero on a failed `expect`, a `wait`
  timeout, or any `ClientError`, so CI reads the exit code. Admin-only actions by
  a non-admin surface the core's `NotAdmin`.

## 4. Bot — end-to-end tests (`bot/tests/`, in-process server)

Each test starts a `TestServer` from `client/tests/support` and drives one or more
`Driver`s; tag each with its spec id.

- [x] 4.1 `// spec: native-clients/native-clients-are-thin-consumers-of-the-device-core`
  and `// spec: native-clients/clients-store-keys-in-an-explicit-0600-key-file-never-silently`:
  a `Driver` opens at a temp dir with a memory key store and drives the core; a
  data-dir open writes a 0600 key file and nothing elsewhere; opening with no data
  dir is refused.
- [x] 4.2 `// spec: native-clients/a-bot-registers-from-an-invite-and-links-further-devices`:
  admin registers from the bootstrap invite, invites Bob, Bob registers; a second
  device links to Bob via request/approve/complete.
- [x] 4.3 `// spec: native-clients/an-admin-bot-drives-lobby-and-named-group-membership`:
  admin adds Bob (MembersChanged + members lists Bob), creates a named group and
  adds Bob; a non-admin add-user fails with `NotAdmin`.
- [x] 4.4 `// spec: native-clients/bots-exchange-text-in-the-lobby-named-groups-and-dms`:
  lobby round-trip (wait + expect), a named-group send, and a DM round-trip via
  `open_dm` with `chats` listing the DM.
- [x] 4.5 `// spec: native-clients/bots-send-and-receive-images-as-the-core-does`:
  admin sends an image file with a caption; Bob waits the image message and
  `download_image` yields bytes that decode as an image.
- [x] 4.6 `// spec: native-clients/a-bot-script-can-wait-on-and-assert-about-events`:
  a `wait` timeout exits non-zero; a mismatched `expect` exits non-zero; a matching
  one exits zero (drive the binary and read its exit code).
- [x] 4.7 `// spec: native-clients/clients-never-store-or-log-decrypted-content`:
  after a send/receive run the bot's data dir holds only the core's files (db,
  media, key file) and no client-written plaintext; captured logs carry no content.
- [x] 4.8 `// spec: native-clients/clients-run-against-an-in-process-server-in-tests-and-a-throwaway-server-by-hand`:
  the suite starts only `TestServer`, no external process and no `local.toml`.

## 5. TUI — state and reducer (`tui/src/app.rs`, `tui/src/ui.rs`)

- [x] 5.1 An `App` holding chat list, selected chat, conversation scroll, composer
  text, connection status and a status/error line. A pure sync reducer folds core
  `Event`s (`Message`, `ChatsChanged`, `MembersChanged`, `Connection`, `Removed`)
  and key inputs into `App`, returning `Action`s (send, open-dm, select-chat,
  quit) for the loop to run (design D6).
- [x] 5.2 `ui::draw(&App, frame)`: chat list pane, conversation pane
  (`history_in`), composer, status line. Layout/command set crib the prior
  project's TUI (reference only).
- [x] 5.3 Unit tests (`tui/tests/`) on the reducer, tagged
  `// spec: native-clients/the-tui-shows-the-chat-list-and-a-live-conversation`:
  an `Event::Message` for the selected chat appends to the pane; a submit returns a
  send `Action`; a `Connection` event updates the status.

## 6. TUI — runtime (`tui/src/main.rs`)

- [x] 6.1 The event loop: a tokio runtime owns the `Client`; `select!` over
  crossterm input and the `EventStream`; run returned `Action`s against the
  `Client`; redraw each frame. Onboarding/admin commands enough to register from an
  invite and start.
- [x] 6.2 Manual-run verification against a throwaway server (design D7): start a
  server with a throwaway `--config` under the git-ignored dir, register the TUI
  from its bootstrap invite, and with a bot in the same lobby confirm the TUI shows
  a bot message live and a bot `expect`s the TUI's reply. Record the result here.
  **Done (2026-12-07, hands-on in a real terminal).** A throwaway `server` ran on
  `127.0.0.1:8444` from an isolated target against a git-ignored data dir; an admin
  bot (`akira@chat`) created the lobby, invited `tui`, and waited. `vyajena-tui`
  registered from the shared base64url **text** invite the admin wrote, connected,
  and showed the lobby. The operator typed `hello from the tui` and submitted:
  the admin bot received it (`message: hello from the tui`) and replied; the TUI
  appended `akira: Hi tui! …` to the conversation pane live (chat list went to
  `lobby (1)`). This run also exercised the text-invite acceptance added to the
  "registers from an invite" requirement.

## 7. Docs and wrap-up

- [x] 7.1 A short `bot/README.md` and `tui/README.md`: the throwaway-server
  workflow (never `local.toml`/the server), the script grammar, and how to run the
  tests. Note the 0600 key-file data-dir requirement.
- [x] 7.2 `cargo build --workspace` clean; `cargo clippy -p bot -p tui
  --all-targets -- -D warnings` clean; `cargo fmt -p bot -p tui -- --check` clean;
  `cargo test -p bot -p tui` green (18 bot + 4 TUI reducer tests);
  `openspec validate native-clients --strict` passes. (Clippy/fmt run on the two
  new crates, the only changed code; the whole workspace still builds.) All tasks
  ticked, including 6.2 (hands-on terminal run, done 2026-12-07 — see its note).
