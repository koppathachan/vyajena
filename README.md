# vyajena2

End-to-end encrypted, old-school text messaging for one admin-run group.
Successor to the original `vyajena` learning experiment.

The MVP is invite-only, text and pictures, end-to-end encrypted with
[OpenMLS](https://openmls.tech/) (RFC 9420), and store-and-forward through a
self-hosted host server. Keys never leave the Rust core on each device;
decrypted text and pictures reach the Flutter UI only to be shown, never stored, logged or
sent from there, except a photo or video the user saves to the phone's gallery. The relay and the server see only ciphertext.

## Architecture

Four components:

- **Flutter UI** — draws screens only (iOS and Android); never opens a
  connection, never stores or logs message text.
- **Rust core** — OpenMLS, networking, local SQLite, keys in the OS key store
  (Keystore/Keychain on phones, the OS keychain on desktop). Linked through
  `flutter_rust_bridge`.
- **Relay** — dumb TCP passthrough so no port opens at home.
- **Server** — routes, orders and queues ciphertext; dispatches wake pings.

Full rationale: [`docs/architecture-decisions.md`](docs/architecture-decisions.md).

## Run the server locally

Needs Rust (stable). Nothing runs as root; data stays in `server/.server-local/`
(git-ignored).

```bash
cargo run -p server -- --config server/local.toml
```

```
first start ──> creates keys + database in server/.server-local/
            ──> logs the TLS pin          (every start, never changes)
            ──> logs the bootstrap invite (ONCE, first start only)
            ──> listening on 127.0.0.1:8443 (TLS 1.3, HTTP/2)
```

- **TLS pin:** the log line `TLS key pin` → field `tls_spki_sha256`. Same on
  every restart.
- **Bootstrap invite:** the log line `bootstrap admin invite created` → fields
  `invite_code` and `payload` (what a client needs: relay address, pin, code).
  It creates the admin, `akira@chat`, and is valid for 7 days.
- **Copy it the first time.** Later starts only say an invite is pending, never
  the code again.
- **Lost it, or want a clean slate?** Stop the server, then:

  ```bash
  rm -rf server/.server-local
  ```

  The next start makes new keys (a new pin) and a new invite.
- **Settings:** `server/local.toml` (port, admin username, paths). An unknown
  or missing field stops the server with the field's name.
- **Stop:** Ctrl-C.

Run the tests (each one starts its own server in a temp folder, so they never
touch `server/.server-local/`):

```bash
cargo nextest run --workspace
```

`cargo nextest` runs each test in its own process, many at once (CI runs it in
four partitions, `.config/nextest.toml`); plain `cargo test --workspace` also
works but runs the client's end-to-end tests one at a time.

## Run the app locally

Two phones on one Mac: an iOS Simulator and an Android emulator chatting
through your local server. Needs Flutter 3.44, Xcode with an iOS Simulator, the
Android SDK with an emulator, and the Rust phone targets (cargokit builds
`bridge/` from Xcode and Gradle):

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios \
  aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
```

```
1. local server        cargo run -p server -- --config server/local.toml
                   copy the bootstrap invite: log line "bootstrap admin
                   invite created", field payload (first start only)
2. iOS Simulator   open -a Simulator
                   cd app && flutter run -d <simulator id>
3. Android         flutter emulators --launch <emulator id>
                   adb reverse tcp:8443 tcp:8443
                   cd app && flutter run -d emulator-5554
4. first phone     paste the bootstrap invite → Check invite → Join
                   → Create the group                   (you are akira@chat)
                   menu → Invite a user → bob → Copy or Share the text
5. second phone    paste bob's invite → Join → "Waiting for the admin's
                   device…" → the admin's phone adds it on its own → chat
```

- **Device ids:** `flutter devices`.
- **Android and 127.0.0.1:** invites name `127.0.0.1:8443`; `adb reverse`
  makes that address on the emulator reach the Mac. Run it again after the
  emulator restarts. The iOS Simulator reaches the Mac directly.
- **Pasting long text:** iOS Simulator: `xcrun simctl pbcopy <simulator id> <
  file`, then long-press the field → Paste. The Android emulator shares the
  Mac's clipboard.
- **Xcode 27.2:** never `flutter build ios --simulator` (Flutter's `lipo` step
  fails); `flutter run -d <simulator id>` builds one architecture and works.
- **The bootstrap invite is single-use.** Once your first phone has joined,
  later runs reuse that phone. A clean slate (`rm -rf server/.server-local`)
  deletes the local server's users and group.

**Shortcuts:** the steps above are in the `Makefile` (`make help` lists them),
one terminal each:

```bash
make rust-targets     # once
make server               # local server (or: make server-relayed, plus make relay)
make ios              # booted iOS Simulator
make android ANDROID_EMULATOR=<id>   # ids: make emulators; adb reverse included
```

**Reset the data** (a clean slate: new server keys, a new bootstrap invite, phones
join again). Stop the server and quit the app runs first, then reset both sides
together. A phone that kept its old identity will not connect to a server with new
keys (the TLS pin changes), and the other way round.

```bash
make server-reset           # the server from `make server`        (server/.server-local/)
make server-relayed-reset   # the server from `make server-relayed` (server/.server-local/relayed/)
make reset-ios          # uninstalls the app from the booted simulator
make reset-android      # uninstalls the app from the emulator
```

Then start the server again, copy the new bootstrap invite from its log (printed
once), and `make ios` / `make android` reinstall the app fresh. With several
simulators booted, pick one with `IOS_DEVICE=<id>` (`make devices`); a second
Android emulator is `ANDROID_DEVICE=<id>`. By hand: `rm -rf server/.server-local`,
`xcrun simctl uninstall <simulator id> com.purplechaamba.vyajena`,
`adb uninstall com.purplechaamba.vyajena`, or Erase All Content and Settings in
the Simulator. `make server-reset` keeps the relayed server's data and the other way
round; the real server is never touched.

`make relay` is a plain TCP passthrough on 127.0.0.1:9443 to the server, for use
with `make server-relayed` (its own data in `server/.server-local/relayed/`; its
invites name port 9443, and a picture store in `server/.server-local/relayed/blobs`,
so pictures work there; `make server` has none, so pictures stay off). It stands in
for a real relay's path.

App tests never touch your local server or its invite:

```bash
cd app && flutter analyze && flutter test        # widget tests, a fake core
app/integration_test/run.sh <device id> [chat|images|closeddm|game|vyrds|quiet]   # the real app on a device
```

`run.sh` starts its own temporary server on a free port in a temp folder (never
`server/local.toml`), plays the admin's device on the Mac through the core
(`bridge/tests/app_peer.rs`, or `app_peer_images.rs` for `images`), and runs
`app/integration_test/` on the device as Bob. `chat`: join, added
automatically, "hi" ⏳ → ✓, "hey" received. `images`: send a picture, open the
admin's (blur, download, viewer), send one while offline (it queues, uploads,
then sends), "Resend picture". `vyrds`: the script also starts a game server,
a federation link and `refereed`; Bob turns Vyrds on, starts a game with the
admin, moves twice and sees the result when the admin resigns. `quiet`: a device
is quiet after seconds; Bob's phone is paused while away, comes back alone, and
Bob evicts a quiet phone. It stops what it started and removes the folder when
done.

**No screenshots, no tapping:** `make test-ios` and `make test-android` run the
`images` scenario (`SCENARIO=chat` for the other) on scratch devices, a
simulator "Vyajena Test" and the emulator AVD `vyajena_test`, which the script
creates or starts if needed. The test clears the app's data on its device,
which is why it never uses the phones you chat on. About 10 s per run once the
app is built. The first run of a freshly built Mac-side peer can take about a
minute: macOS scans every new binary on its first start (the script waits
up to four minutes for it). `make test-bridge` runs the same pictures through
the bridge without a device.

## Games and the referee

Games are played in a chat's hidden game group. A chat server offers its
clients one referee, a service account on another server (the game server),
and says which games that referee plays:

```toml
# chat server
[game]
referee = "referee@<game server id>"
kinds = ["pipopipette", "vyrds"]   # absent: Pipopipette alone
```

- **Pipopipette** is judged by the phones; the referee only keeps results and
  sends game pushes.
- **Vyrds** is judged by the referee (change `vyrds-games`): it holds the bag
  and the racks, and a move counts when it answers. List `"vyrds"` only when
  the referee has its `[vyrds]` settings.

To play locally you need a chat server, a game server, a federation link
between them (`[[federation_link]]` on each side), and `refereed`:

```bash
cargo run -p refereed -- identity --config <refereed.toml>   # prints the referee's public key
cargo run -p server -- --config <game.toml>                  # [referee_account] holds that key
cargo run -p server -- --config <chat.toml>                  # [game] as above
cargo run -p refereed -- --config <refereed.toml>
```

- `refereed/refereed.example.toml` and the comments at the end of
  `server/local.toml` show every key. Use config files and data folders of
  your own; `server/local.toml` is the owner's local server.
- For Vyrds, `refereed.toml` needs `[vyrds]` with the ruleset and the word
  lists. They are data files of the Vyrds repository (`data/classic.json`,
  `data/words/*.vwl`), taken at the revision the workspace `Cargo.toml` pins.
- The Vyrds crates and the `vyrds_ui` Flutter package come from the public
  Vyrds repository at one pinned commit. On a machine whose git config
  rewrites GitHub URLs to SSH, cargo must fetch with the git command line:
  `export CARGO_NET_GIT_FETCH_WITH_CLI=true`.

## Deployment

Deployment tooling is private to the owner. The repository holds only the
server binaries and `tools/build-server.sh`, which builds them for arm64 Linux
in a container (`target/server/`).

## Push

A closed app is woken by a notification with one fixed text, "New message":
no content, sender, group or count reaches Google or Apple (change `push`).
Android: FCM HTTP v1; iOS: APNs with a
`.p8` key, no Firebase on iOS. The review server only logs pings.

The push keys live in one process: `vyajena-notify`, a loopback notifier (change
`notifier-service`). The chat server holds no key: it decides whom to wake and
sends `WakePayload{queued}` to the notifier's `chat.sock`. The game referee
gets `game.sock` (sealed game pushes). Each socket's group is its caller's role.


- The chat server and the notifier stay loopback-only; pushes leave through
  an egress proxy that reaches only the push hosts.
- The chat server's `[notifier] socket` picks the notifier; without it, wake
  pings are only logged (local runs, tests, the review server).
- A platform without its key is answered `NO_CREDENTIALS`.
- Run it locally: `cargo run -p notifier -- --config <push.toml>` binds the
  `chat_socket` and `game_socket` paths in that file.
- The app asks for notification permission once, at its first connect after
  joining, and registers its token through the core on every connect.
- Android builds without `~/.vyajena-push/google-services.json` have no push;
  release builds refuse to build without it (`-Pvyajena.allowNoPush=true` for
  throwaway tests).

## Server instances

One host can run **several independent server instances**, each with its own admin
— so a friend can be the sole admin of their own server on the owner's box. The
real and review servers are the first two such instances. Change `multi-server-instances` (the prerequisite for
`server-federation`).

Each instance is fully isolated: its own `server_id`, SQLite database, keys,
config and system user. A crash or process-level compromise
stays contained to one instance; no instance's user can read or write another's
state.


- **Host access is the only authority.** There is no network, API or RPC path to
  create an instance — exactly like `admin-reset` and `review-invite`.
- **One box is one host trust domain.** Isolation covers crash and process-level
  compromise between instances, not the host's root: root can read any co-located
  instance's database (metadata) and keys, and could impersonate or deny it
  service, but never read message content (end-to-end encrypted, keys never leave
  client cores). Co-locating several admins' instances assumes they trust the host;
  mutually-distrusting operators use separate boxes and federation, not
  co-location.

## Run your own server

The published app has no server built in: the invite a user pastes carries the
relay address, the server's TLS pin and its `server_id`, and the app trusts only
that pin. Anyone can run a server and hand out invites to it.

```
operator: server (TOML) ──> relay (own or shared) ──> public host:port
user:     paste invite  ──> app pins that server ──> joins its lobby
```

The server reads one TOML file (`--config`); `server/local.toml` is an
example. The fields an operator sets:

| Field | What it is |
|---|---|
| `server_id` | The server's id: every user id is `name@server_id`. |
| `admin_username` | The first admin; the bootstrap invite is for `admin_username@server_id`. |
| `listen_address` | Where the server listens, e.g. `127.0.0.1:8443` behind a relay. |
| `public_address` | The relay's public `host:port` written into invites (defaults to `listen_address`). |
| `database_path` | The SQLite database. |
| `key_dir` | The TLS and MLS signing keys, made on first start; the TLS pin never changes. |
| `[blob_store]` | **Required for pictures, voice and video.** Without it the server carries text only and every `Blobs` call returns `UNAVAILABLE`. |

- **First start** logs the bootstrap invite once (see "Run the server locally");
  the admin joins with it, then invites everyone else from the app.
- **Relay: own or shared, both work.** Run your own relay (any TCP passthrough), or
  get a tunnel slot on someone else's. A shared relay sees only TLS traffic
  metadata, never content; the invite simply names whichever relay you use.
- **Talking to another server's users** is federation between the two servers
  (change `server-federation`), not one app holding two accounts.
- **One server and one identity per install.** The app keeps a single server,
  pin and user. Several servers or accounts in one install is out of scope.

## Release

The app ships privately for now: Play internal testing, and TestFlight
internal testing once the Apple account exists (change `app-release`).
The owner's runbook is private. In short:

```bash
app/store/build-aab.sh                      # signed bundle, upload key from the Keychain
app/store/build-ipa.sh                      # signed App Store IPA (team in Xcode)
app/store/release-check.sh                  # every line must PASS before an upload
```

Keys never enter the repo or CI. Store texts, privacy answers, icons
(`app/store/icons.sh`) and screenshots (`app/store/screenshots.sh`, fake core
only) live in `app/store/`.

Each `app-v*` tag also makes a **draft GitHub Release** (change
`github-release-distribution`) for the owner to publish:

- **macOS**: `vyajena-<version>-macos-arm64.dmg`, Developer ID signed and
  notarized. Apple Silicon only; Intel Macs are not supported yet. Open the
  `.dmg` and drag the app to Applications. The Mac is one more device of the
  same user: link it from the phone like a tablet.
- **Android**: `vyajena-<version>-android.apk`, signed with the distribution
  key (not Play's), so a Play install and an APK install cannot update each
  other; uninstall one to switch. Allow installs from your browser or file
  manager, then open the APK. Check the signer with
  `apksigner verify --print-certs` against the fingerprint in
  `app/store/signing.md`.
- **Verify** a download with `shasum -a 256 -c SHA256SUMS --ignore-missing`.

## Development

This project is spec-driven with [OpenSpec](https://github.com/Fission-AI/OpenSpec).
Every non-trivial change starts as a proposal:

```bash
# propose a change
openspec list          # see active changes
# or in Claude Code:
/opsx:propose "your idea"
```

Project context, invariants and conventions live in
[`openspec/config.yaml`](openspec/config.yaml); agent workflow in
[`CLAUDE.md`](CLAUDE.md).

### Working with worktrees

Create new git worktrees with `make worktree NAME=<name>`, not a bare `git
worktree add`. Builds share one cargo target via a git-ignored
`.cargo/config.toml` (an absolute local path that must not reach Linux/host/CI),
which `git worktree add` does not copy — a worktree without it builds cold into
a local ~20 GB `./target` and ignores the shared cache. `make worktree` creates
the worktree off `origin/main` and copies the config in.

## Status

MVP, in progress. The `vyajena.v1` wire contract and the shared `protocol`
crate are in place (OpenSpec change `core-wire-protocol`), the server runs
locally (`server-core`), and the device core (`client/`, `client-core`) is
a Rust library that signs up, links devices, runs the MLS group and sends and
receives text, tested end to end against the real server. The Flutter app
(`app/`, `bridge/`, change `flutter-app`) runs on the iOS Simulator and the
Android emulator against a local server: join from an invite, automatic add of
invited users, chat with send status and notices (renames, members joining,
devices added or removed, this device removed), profiles, members, linking
a device by text, and the admin screens. It reconnects as soon as the
phone's network comes back. The server runs on the owner's host, reached from
anywhere through a relay. A closed app gets a content-free
"New message" notification through FCM or APNs (change `push`). Release builds are ready for Play internal testing and TestFlight
(`app-release`).

Next, in order: question-and-answer verification
(`qa-verification`), then the terminal client.
Desktop builds come later. See the open decisions in the architecture doc.

## License

GNU Affero General Public License v3.0 (`LICENSE`), like the original vyajena
(now `koppathachan/vyajena-legacy`). Running a modified server for others
means offering them its source.
