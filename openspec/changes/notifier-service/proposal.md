## Why

Push delivery lives inside the chat server today (`server/src/push`). That process
holds the APNs `.p8` key and the FCM service account, so a bug or RCE in the chat
server can push any text to every user of the app. The owner decided (2026-12-19)
to make notifications their own concern: one loopback notifier that holds the push
keys and sends, used by the chat server and, next, by the game referee
(`referee-game-push`). The referee must be able to push without a second copy of
the keys, and without gaining a way to send arbitrary text.

Each caller keeps its own policy (whom to wake, when, how often). The notifier
only delivers. It never learns why a push is sent.

## What Changes

- **New shared crate `push`**, lifted from `server/src/push`: APNs and FCM
  providers, JWT, retries and backoff, the payload builder and its allow-list,
  the egress proxy. No behaviour change for the chat wake payload.
- **New daemon `vyajena-notify`** (binary in a new `notifier/` crate), built on
  `push`:
  - the **only** process that can read the push credentials;
  - one gRPC service, `Notifier.Send`, over **Unix sockets** only, one socket per
    caller role (`chat.sock`, `game.sock`);
  - payload kinds are closed: `Wake{queued}` (the chat server's wake, unchanged)
    and `Sealed{kid, ciphertext}` (the referee's encrypted game push). The role
    decides which kind a caller may send;
  - the request carries a target (platform + token) and a payload only: no user,
    device, group, sender or reason;
  - retries 429/5xx itself; answers `SENT`, `TOKEN_INVALID`, `RETRY_LATER` or
    `REJECTED`;
  - per-token and per-role rate ceilings as a backstop under each caller's policy;
  - stores no tokens (pass-through).
- **Callers depend on a `Notifier` trait** (in `push`), not a transport. Config
  picks the implementation: `LocalSocketNotifier` (built here, the sockets),
  `LoggingNotifier` (tests, local runs, review server), or `RemoteNotifier` (gRPC
  over mutual TLS to a notifier on another host, roles bound to pinned caller
  keys). `RemoteNotifier` is **designed in design D11 and not built**: no tasks.
- **Chat server**: drops `--push` and never loads push credentials. With
  `[notifier] socket = ...` in its config it sends each wake through
  `LocalSocketNotifier`; without it, it uses `LoggingNotifier`.
  Its wake policy (`ping_offline`, backlog, mutes, channels, sweep, `PingLimiter`)
  is unchanged.
- **Deploy (`deploy/server/`)**: a new sandboxed `vyajena-notify.service`, its
  system user and two socket groups; credentials move from
  `/var/lib/vyajena/push/` to `/var/lib/vyajena-notify/push/`; `deploy.sh`
  starts the notifier before the chat server and handles rollback;
  `vyajena.service` loses `--push`; the egress proxy is reached only by the
  notifier.
- **Proto**: new `proto/vyajena/v1/notify.proto` (`service Notifier`). It is a
  loopback-only, host-internal contract in the `vyajena.v1` package; no device or
  peer ever calls it.

## Capabilities

### New Capabilities
- `push-notifier`: the notifier daemon, its interface, caller roles, payload
  allow-list, retries, rate ceilings, logs and failure modes.

### Modified Capabilities
- `server-runtime`: ADDED "Wake pings go through the notifier" (the chat server
  sends through the notifier and holds no push credentials).
- `server-deployment`: ADDED the notifier unit's sandbox, the credential move and
  the deploy order. Existing requirements are not restated, because the active
  changes `push` and `notification-fixes` already modify them.

## Decisions

Resolved (owner, 2026-12-19): the notifier is a separate loopback daemon, the
sole key holder, and callers keep their own policy. Callers depend on a
`Notifier` trait; `RemoteNotifier` is designed, not built (design D11).

Accepted (owner, 2026-12-19): token handles are **deferred** (design D9). The
notifier passes tokens through; `Target` is a oneof, so a handle can be added
later. No open decisions remain.

## Impact

- **Proto**: new `notify.proto`. `cargo run -p pbgen` writes the notifier's
  server stubs and the callers' client stubs (not into `client/src/pb.rs`: no
  device ever calls it).
- **Crates**: new `push` (library) and `notifier` (binary); `server` depends on
  `push` and replaces `PushProvider`/`LoggingProvider` with `Arc<dyn Notifier>`
  (`LocalSocketNotifier` or `LoggingNotifier`).
- **protocol/**: new `push_notifier.rs` (socket names, rate ceilings, the sealed
  payload size and fallback text).
- **Deploy**: new unit, user, groups, sockets; `vyajena.service`, `push.toml`
  (moves to `/etc/vyajena-notify/`), `deploy.sh`, `harden.sh`.
  A **server deploy is needed**, with the owner's demo sign-off first.
- **Device, relay, federation**: unchanged.
