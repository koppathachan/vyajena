# vyajena-tui

A terminal chat client for vyajena2: a thin ratatui UI over the device core
(`client::Client`), for dev use against a local server. It builds on `client/`
directly, never on `bridge/`, and does no protocol work itself — the core owns
MLS, membership, transport, storage and keys.

## Build

```
cargo build -p tui
```

The binary is `vyajena-tui`.

## Run

```
vyajena-tui --data-dir <dir> [--invite <invite-file>]
```

- `--data-dir` (required): where the core keeps its database and a **0600 key
  file** (`<dir>/keys`). This is an explicit opt-in to a key file; the TUI never
  invents a key location.
- `--invite` (first run only): an invite file to register this device from,
  either the base64url text the server logs / an admin shares or raw payload
  bytes. Omit once the device is registered.

The UI: a chat list on the left (lobby, named groups, DMs), a conversation pane,
a composer, and a status line.

| Key | Action |
| --- | --- |
| type + `Enter` | send to the selected chat |
| `↑` / `↓` | move between chats |
| `Backspace` | edit the composer |
| `Ctrl+C` / `Esc` | quit |

## Local server (throwaway)

Bring up a throwaway server and register the bot/TUI exactly as in
[`bot/README.md`](../bot/README.md#run-against-a-local-server-throwaway-never-the-pi--never-localtoml):
a `server --config <toml>` in a git-ignored directory, with its first-start
bootstrap invite written to a file and passed as `--invite`. Never
`server/local.toml`, never the deployed relay / host server.

Drive the TUI and a `vyajena-bot` in the same lobby to see messages flow both
ways.

## Tests

```
cargo test -p tui
```

The reducer (`src/app.rs`) is pure and `Client`-free, so its tests
(`tests/reducer.rs`) run without a server: they feed it the same `Event`s the
core emits and the key presses the runtime forwards.
