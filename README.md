# vyajena2

End-to-end encrypted, old-school text messaging for one admin-run group.
Successor to the original `vyajena` learning experiment.

The MVP is invite-only, text and pictures, end-to-end encrypted with
[OpenMLS](https://openmls.tech/) (RFC 9420), and store-and-forward through a
self-hosted host server. Keys never leave the Rust core on each device;
decrypted text and pictures reach the Flutter UI only to be shown, never stored, logged or
sent from there. The relay and the server see only ciphertext.

## Architecture

Four components:

- **Flutter UI** — draws screens only (iOS and Android); never opens a
  connection, never stores or logs message text.
- **Rust core** — OpenMLS, networking, local SQLite, keys in the OS key store
  (Keystore/Keychain on phones, the OS keychain on desktop). Linked through
  `flutter_rust_bridge`.
- **GCP relay** — dumb TCP passthrough so no port opens at home.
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
  It creates the admin, `akhil@chat`, and is valid for 7 days.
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
                   → Create the group                   (you are akhil@chat)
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
round; the real server is never touched (its reset is `deploy/server/deploy.sh --reset`).

`make relay` is a plain TCP passthrough on 127.0.0.1:9443 to the server, for use
with `make server-relayed` (its own data in `server/.server-local/relayed/`; its
invites name port 9443, and a picture store in `server/.server-local/relayed/blobs`,
so pictures work there; `make server` has none, so pictures stay off). It stands in
for the real relay's path, not for rathole.

App tests never touch your local server or its invite:

```bash
cd app && flutter analyze && flutter test        # widget tests, a fake core
app/integration_test/run.sh <device id> [chat|images]   # the real app on a device
```

`run.sh` starts its own temporary server on a free port in a temp folder (never
`server/local.toml`), plays the admin's device on the Mac through the core
(`bridge/tests/app_peer.rs`, or `app_peer_images.rs` for `images`), and runs
`app/integration_test/` on the device as Bob. `chat`: join, added
automatically, "hi" ⏳ → ✓, "hey" received. `images`: send a picture, open the
admin's (blur, download, viewer), send one while offline (it queues, uploads,
then sends), "Resend picture". It stops the server and removes the folder when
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

## Run on the server

The real server (a Linux host, Debian 13, reached over SSH on its home network) runs the server
as `vyajena.service` on its loopback port only, and `vyajena-tunnel.service`
(rathole) dials out to the relay. Devices anywhere dial `vyajarelay.purplechaamba.com:443`;
nothing listens at home but SSH from the home network. Needs Docker Desktop on
the Mac (`build.sh` starts it), the server login with passwordless sudo, and the
relay's secrets in `~/.vyajena-relay/` (see Relay). `SERVER=user@host` overrides the
target for every script.

**Network settings.** The repository holds no real address or port. Copy
`deploy/network.conf.example` to `~/.vyajena-relay/network.conf` (mode 0600) and
fill in the host's SSH target and static address, its home network and router,
the admin username, the loopback ports, the relay's tunnel and review ports, the
relay subnet and Google's IAP range. `deploy/network.sh` loads it for every
script in `deploy/relay/` and `deploy/server/`; a missing key stops the script by name.
The port 443 devices dial and SSH's 22 are the only fixed ones.

```
build     deploy/server/build.sh        arm64 release builds in containers
                                    -> target/server/vyajena-server, target/server/rathole
deploy    deploy/server/deploy.sh       build, harden the host, install, restart
          deploy/server/deploy.sh --no-build   install the last build as is
          deploy/server/deploy.sh --rollback   back to the previous server binary
          deploy/server/deploy.sh --reset      pre-change step, then DELETE the group (asks for "server")
check     ~/.vyajena-relay/check.sh     the private hardening check (not in the repo)
logs      ssh <user>@<server-address> sudo journalctl -u vyajena -u vyajena-tunnel -u vyajena-egress -f
```

- **Config:** `deploy/server/config.toml`, `tunnel.toml` and
  `vyajena-tunnel.service` are templates; `deploy.sh` fills in the relay's
  address and the tunnel token from `~/.vyajena-relay/`
  (`deploy/relay/render.sh`) and pipes them over SSH. The token file on the server
  is `/etc/vyajena/tunnel.toml`, root only.
- **Bootstrap invite:** a first install or a `--reset` saves it to
  `INVITE_DIR/bootstrap-invite-<UTC time>.txt` (owner only; `INVITE_DIR`
  defaults to `~/.vyajena-relay/invites`) instead
  of printing it. Lost it?
  `ssh <user>@<server-address> sudo journalctl -u vyajena -o cat | grep "bootstrap admin"`.
  It creates the admin `ADMIN_USERNAME@purplechaamba.com` (`deploy/server/config.toml`) and
  is valid for 7 days.
- **TLS pin:** every deploy prints `tls_spki_sha256`. Upgrades keep
  `/var/lib/vyajena` (database and keys), so it changes only with `--reset`
  or a rotation (below).
- **Reset** (`--reset`): type `server` to confirm, the owner's pre-change step runs
  first (`PRE_CHANGE`, default `~/.vyajena-relay/pre-change.sh`; missing or
  failing, nothing changes), then the database and keys are deleted and
  the server starts fresh: new pin, new bootstrap invite, every device re-joins.
- **Hardening** (`harden.sh`, run by every deploy, idempotent): the `vyajena`
  system user, SSH keys only and no root login, nftables (only SSH from
  `<home-lan>`, inbound IPv6 dropped), unattended security updates
  without automatic reboots, mDNS off, and the static address. SSH, firewall
  and address changes arm an automatic undo for 2 minutes and keep it only
  after a new SSH connection from the Mac gets in.
- **Static address:** `<server-address>` is set on the server's `eth0` (NetworkManager),
  for SSH from the Mac. If the router hands it to another device, the private
  hardening check (`~/.vyajena-relay/check.sh`) warns; reserve
  `<server-address>` for MAC `<server-mac>` on the router, or shrink its DHCP
  pool.
- **Pending reboot:** updates install by themselves but never reboot;
  the private hardening check (`~/.vyajena-relay/check.sh`)
  warns when a reboot is pending. Reboot when convenient:
  `ssh <user>@<server-address> sudo reboot`. The tunnel comes back by itself.
- **Status screen** (optional, off by default): `STATUS_DISPLAY=piscreen` in
  your own `~/.vyajena-relay/server.conf` (read after
  `deploy/server/server.conf`, which leaves it empty) puts a read-only status
  screen on a 3.5" SPI panel fitted to the host's GPIO header: each service up or DOWN, uptime, CPU
  temperature, memory and disk use, redrawn every 5 seconds. It replaces the
  login prompt on the first console, takes no input, shows no address, port or
  name, and runs sandboxed with no network (`vyajena-status.service`).
  `deploy.sh` installs it and owns the display's overlay in one marked block
  of `/boot/firmware/config.txt`; it never reboots, and says when a reboot is
  needed. Leave the setting empty for no screen; the next deploy removes it.

### Rotate the TLS key

Devices pin the server's TLS key. A rotation replaces it without re-joining
anyone: the new certificate carries a statement signed by the owner's
**rotation authority**, an Ed25519 key that lives only on the Mac
(`~/.vyajena-relay/tls-rotation.key`), and every device and federation peer
that holds the authority follows the new key (change `tls-key-rotation`).

1. **Once:** `deploy/relay/secrets.sh` makes the key. Back it up and prove the
   copy: `deploy/relay/secrets.sh rotation-key show` (terminal only), store the
   line in the password manager, then `deploy/relay/secrets.sh rotation-key
   verify` and paste it back. Only then does `deploy.sh` install the public
   half on the server; the private hardening check (`~/.vyajena-relay/check.sh`)
   fails while the certificate lacks it. On a new Mac, `rotation-key restore` writes the key
   from the stored line.
2. **Wait for the devices:** each device learns the authority on its next
   connection and reports it. `vyajena-server rotate-tls status --config
   /etc/vyajena/config.toml` on the server lists every device (and federation
   link) as ready, not ready or inactive.
3. **Rotate:** `deploy/server/deploy.sh --rotate-tls` runs the pre-change step, stops while any
   active device is not ready, has the server prepare the next key, signs the
   statement on the Mac, commits it on the server, restarts the service and
   checks that the relay presents the new key. In an emergency,
   `--strand alice@<server_id>,bob@<server_id>` goes ahead when every not-ready
   device belongs to a named user; those devices need a new invite.

There is no way back to an old key after a rotation. The review server and
each instance have their own key folder and rotate separately.

## Push

A closed app is woken by a notification with one fixed text, "New message":
no content, sender, group or count reaches Google or Apple (change `push`).
Android: FCM HTTP v1 (Firebase in GCP project `vyajena`); iOS: APNs with a
`.p8` key, no Firebase on iOS. The review server only logs pings.

The push keys live in one process: `vyajena-notify`, a loopback notifier (change
`notifier-service`). The chat server holds no key: it decides whom to wake and
sends `WakePayload{queued}` to the notifier's `chat.sock`. The game referee
gets `game.sock` (sealed game pushes). Each socket's group is its caller's role.

```
keys      ~/.vyajena-push/ (0700, files 0600; never in the repo)
            fcm-service-account.json   service account vyajena-push@vyajena.iam (FCM only)
            AuthKey_<key id>.p8        the APNs key, named as Apple downloads it
            google-services.json       read by Gradle for Android builds (not sent to the server)
notifier  vyajena-notify.service       user vyajena-notify; keys in /var/lib/vyajena-notify/push
          /run/vyajena-notify/chat.sock  group vyajena-notify-chat (user vyajena only)
          /run/vyajena-notify/game.sock  group vyajena-notify-game (user refereed only)
deploy    deploy/server/deploy.sh      starts the notifier with the keys, then the chat server
egress    vyajena-egress.service       127.0.0.1:<egress port>, CONNECT only to fcm.googleapis.com,
                                       oauth2.googleapis.com, api(.sandbox).push.apple.com:443
check     ~/.vyajena-relay/check.sh    the private hardening check (not in the repo)
logs      ssh <user>@<server-address> sudo journalctl -u vyajena | grep "wake ping"
          ssh <user>@<server-address> sudo journalctl -u vyajena-notify
```

- The chat server and the notifier stay loopback-only; pushes leave through
  the egress proxy (`/etc/vyajena-notify/push.toml`: `credentials_dir`,
  `proxy`, APNs team and topic).
- The chat server's `[notifier] socket` picks the notifier; without it, wake
  pings are only logged (local runs, tests, the review server).
- A platform without its key is answered `NO_CREDENTIALS`; add the key and
  deploy again.
- Run it locally: `cargo run -p notifier -- --config <push.toml>` binds the
  `chat_socket` and `game_socket` paths in that file.
- The app asks for notification permission once, at its first connect after
  joining, and registers its token through the core on every connect.
- Android builds without `~/.vyajena-push/google-services.json` have no push;
  release builds refuse to build without it (`-Pvyajena.allowNoPush=true` for
  throwaway tests).

## Relay

A GCP e2-micro (`vyajena-relay`, `asia-south1-c` Mumbai, project
`vyajena`, its own VPC) runs rathole 0.5.0 as a dumb TCP passthrough: 443
for devices, <tunnel-port> for the server's tunnel (Noise, the relay's key pinned on the
Server, plus a token). TLS ends on the server. A reserved static IPv4, named `vyajarelay.purplechaamba.com` (an A record
the owner keeps at the domain's DNS host),
about $3.65/month; the VM is not in the free tier (about $11/month in all,
Mumbai e2-micro + IP + disk). SSH only through Google IAP. It holds
no state: logs in RAM, no service account. Names and sizes:
`deploy/relay/relay.conf`. Every script but `secrets.sh` needs a valid
`gcloud auth login` (run it yourself).

```
secrets   deploy/relay/secrets.sh   token, Noise keys, SSH key -> ~/.vyajena-relay/ (once)
create    deploy/relay/create.sh --dry-run   print the gcloud commands
          deploy/relay/create.sh    VPC, firewall, static IP, VM (idempotent)
build     deploy/relay/build.sh     rathole for amd64 -> target/relay/rathole
deploy    deploy/relay/deploy.sh    build, harden, install, restart (--no-build, --rollback)
check     deploy/relay/check.sh     GCP + host + ports; FAIL <name> per problem
shell     deploy/relay/ssh.sh       SSH over IAP (or one command)
```

- **Secrets** live only in `~/.vyajena-relay/` (0700, files 0600): `token`,
  `noise.key`, `noise.pub`, `ssh_ed25519`, plus `relay.env` (the address) and
  `known_hosts` (the VM's host key, read from guest attributes). Keep a copy
  in the password manager; never put them in the repo.
- **Rebuild:** the VM is disposable. Delete it and run `create.sh` and
  `deploy.sh` again; keep the static address, which every invite names.
- **Rathole** is built from its crates.io source with its own lock file
  (`--locked`) in a `rust:1.79` container (its lock does not build on newer
  Rust). The server's copy comes from `deploy/server/build.sh`.

## Review server

Store reviewers (Play, App Store) get their own server, never the real group:
`vyajena-review.service` on the server (user `vyajena-review`, data in
`/var/lib/vyajena-review`, `127.0.0.1:<review-server-port>`, ids `<name>@review.purplechaamba.com`),
reached at **`vyajarelay.purplechaamba.com:<review-port>`** through the same tunnel with
its own token. Change `review-server`.

```
invite      deploy/server/deploy.sh --review-invite   the reusable admin invite
            -> INVITE_DIR/review-admin-invite-<UTC>.txt (owner only;
            paste it into Play and App Store once; never into the repo)
reset       deploy/server/deploy.sh --reset-review    wipes only the review server (type its id);
            new pin, so run --review-invite again and update the store forms
check       ~/.vyajena-relay/check.sh                 the private hardening check (not in the repo)
```

- **One reusable admin invite** (change `review-admin-invite`): `review.toml`
  sets `[review] reusable_admin_invite = true`. The invite never expires and is
  never used up. Each reviewer who pastes it becomes the admin; **the last join
  wins**: the reviewer before is removed, the lobby starts fresh and its members
  are re-added. A removed reviewer reinstalls the app and pastes it again.
- The review server mints no bootstrap invite. Never set `[review]` on the real
  server.
- `deploy/server/deploy.sh` installs and upgrades both servers.

## Server instances

One host can run **several independent server instances**, each with its own admin
— so a friend can be the sole admin of their own server on the owner's box. The
real and review servers are the first two such instances; new ones are added with
the template unit. Change `multi-server-instances` (the prerequisite for
`server-federation`).

Each instance is fully isolated: its own `server_id`, SQLite database, keys,
config, system user `vyajena-<name>`, state dir `/var/lib/vyajena-<name>` (mode
0700) and the `vyajena@.service` sandbox. A crash or process-level compromise
stays contained to one instance; no instance's user can read or write another's
state.

```
provision   deploy/server/provision.sh <name> <server_id> [admin_username]
            creates the user, /var/lib/vyajena-<name>, /etc/vyajena/<name>/config.toml
            and vyajena@<name>.service, starts it, and saves the bootstrap invite to
            INVITE_DIR/instance-bootstrap-invite-<name>-<UTC>.txt (owner
            only). Records the instance in ~/.vyajena-relay/network.conf (INSTANCES).
deploy      deploy/server/deploy.sh                   upgrades the real, review and
            every configured instance (they share the one binary)
check       ~/.vyajena-relay/check.sh                 the private hardening check (not in the repo)
```

- **Host access is the only authority.** There is no network, API or RPC path to
  create an instance — exactly like `admin-reset` and `--review-invite`. A new
  instance is never a review server (`provision.sh` and the private hardening
  check both refuse a `[review]` table).
- **One box is one host trust domain.** Isolation covers crash and process-level
  compromise between instances, not the host's root: root can read any co-located
  instance's database (metadata) and keys, and could impersonate or deny it
  service, but never read message content (end-to-end encrypted, keys never leave
  client cores). Co-locating several admins' instances assumes they trust the host;
  mutually-distrusting operators use separate boxes and federation, not
  co-location.
- **Relay routing is owner-gated.** `provision.sh` assigns the instance's relay
  port and records it, then prints the owner-run steps to wire the relay (adding a
  rathole service and a GCP firewall rule touches GCP, so it is never automated).

## Run your own server

The published app has no server built in: the invite a user pastes carries the
relay address, the server's TLS pin and its `server_id`, and the app trusts only
that pin. Anyone can run a server and hand out invites to it.

```
operator: server (TOML) ──> relay (own or shared) ──> public host:port
user:     paste invite  ──> app pins that server ──> joins its lobby
```

The server reads one TOML file (`--config`); `server/local.toml` and
`deploy/server/config.toml` are examples. The fields an operator sets:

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
- **Relay: own or shared, both work.** Run your own relay (`deploy/relay/`), or
  get a tunnel slot on someone else's. A shared relay sees only TLS traffic
  metadata, never content; the invite simply names whichever relay you use.
- **Talking to another server's users** is federation between the two servers
  (change `server-federation`), not one app holding two accounts.
- **One server and one identity per install.** The app keeps a single server,
  pin and user. Several servers or accounts in one install is out of scope.

## Release

The app ships privately for now: Play internal testing, and TestFlight
internal testing once the Apple account exists (change `app-release`).
[`docs/release.md`](docs/release.md) lists every owner step. In short:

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
phone's network comes back. The server runs on the real server
(`deploy/server/`, change `server-deployment`), reached from anywhere through the GCP
relay (`deploy/relay/`, change `relay`). A closed app gets a content-free
"New message" notification through FCM or APNs (change `push`). Release builds are ready for Play internal testing and TestFlight
(`app-release`).

Next, in order: question-and-answer verification
(`qa-verification`), then the terminal client.
Desktop builds come later. See the open decisions in the architecture doc.

## License

GNU Affero General Public License v3.0 (`LICENSE`), like the original vyajena
(now `koppathachan/vyajena-legacy`). Running a modified server for others
means offering them its source.
