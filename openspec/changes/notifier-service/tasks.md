# Tasks: notifier-service

Owner-approved (2026-12-19). Build this **before** `referee-game-push`, which uses
the game socket. Proto first. Touches `proto/`, `protocol/`, `pbgen/`, a new `push/`
crate, a new `notifier/` crate, `server/` and `deploy/server/`. Ends in a server
deploy, which needs the owner's demo sign-off first. `RemoteNotifier` (design D11)
is designed only: no task here builds it.

## 1. Spike
- [x] 1.1 Spike S1 (design D2), in `spikes/notify-sockets/`, on a host with the
  production systemd version. Run two sandboxed units as specified and check:
  - each caller can connect only to its own socket;
  - what `SO_PEERCRED` reports with `PrivateUsers=yes`.
  Record the result under D2, choose the uid-check option, and delete the spike.
  Done: systemd socket units make the sockets; no uid check (design D2).

## 2. Proto
- [x] 2.1 `proto/vyajena/v1/notify.proto`, as in design D3:
  - `service Notifier { rpc Send }`, `SendRequest`, `Target` (a oneof, token only),
    `WakePayload`, `SealedPayload`, `SendResponse`;
  - enums `SendOutcome` and `RejectReason`;
  - a header saying it is host-internal and never called by a device or peer.
- [x] 2.2 `buf lint` and `buf breaking --against '.git#branch=main'` are clean.
- [x] 2.3 `pbgen`: write the notifier's server stubs to `notifier/src/pb.rs` and
  the client stubs to `push/src/pb.rs`. Keep `Notifier` out of `client/src/pb.rs`.
  Run `cargo run -p pbgen` and commit the output.

## 3. protocol/
- [x] 3.1 `protocol/src/push_notifier.rs`:
  - the socket file names;
  - `NOTIFY_CALL_TIMEOUT`, `NOTIFY_TOKEN_PER_MINUTE`, `NOTIFY_TOKEN_PER_HOUR`,
    `NOTIFY_ROLE_PER_MINUTE`;
  - `SEALED_PUSH_KID_BYTES`, `SEALED_PUSH_CIPHERTEXT_BYTES`;
  - `SEALED_FALLBACK_TEXT = "Game update"`, `GAME_COLLAPSE_KEY = "game"`;
  - a rate-ceiling rule (a pure function of the send history and now).
- [x] 3.2 Fast tests in `protocol/tests/`: `// spec:
  push-notifier/rate-ceilings-per-token-and-per-role` (per-token minute, per-token
  hour, per-role).

## 4. The `push` crate (a move, then one addition)
- [x] 4.1 Move `server/src/push/` into a new workspace crate `push/`: providers,
  JWT, `http`, `config`, `payload`, `proxy`. The existing tests must pass
  unchanged in `push/tests/`. `server` re-exports what it still uses. No
  behaviour change.
- [x] 4.2 `payload`: add the `Sealed` kind for APNs and FCM (design D4). Replace
  `is_wake_only` with `is_allowed(kind, body)`, which has a closed leaf set per
  kind and checks that `k` and `e`/`g` decode to the exact lengths.
- [x] 4.3 Fast tests: `// spec:
  push-notifier/the-notifier-builds-every-payload-from-a-closed-allow-list`:
  - the wake body is byte-identical to today's;
  - the sealed body's APNs and FCM shapes;
  - an extra field fails;
  - a different fallback text fails;
  - wrong `kid` and ciphertext lengths fail;
  - a sealed body never carries `queued`.
- [x] 4.4 `push::Notifier` trait and `SendResult` (design D11), with
  `LocalSocketNotifier` (a tonic client over a Unix socket, a
  `NOTIFY_CALL_TIMEOUT` deadline, transport errors mapped to `NotSent`) and
  `LoggingNotifier`. `RemoteNotifier` is not built (D11).
- [x] 4.5 Config parsing shared by callers: `socket` gives
  `LocalSocketNotifier`, no section gives `LoggingNotifier`, `endpoint` or both
  keys refuse to start. Fast tests: `// spec:
  push-notifier/callers-depend-on-a-notifier-interface`.

## 5. The `notifier` crate (`vyajena-notify`)
- [x] 5.1 Binary:
  - `--config /etc/vyajena-notify/push.toml` (today's `PushSettings` fields plus
    the two socket paths and their allowed uids);
  - loads credentials with today's owner-only check;
  - binds the two sockets, mode 0660, with no TCP listener;
  - stops cleanly on SIGTERM.
- [x] 5.2 The `Send` service:
  - role from the accepting socket;
  - the `SO_PEERCRED` check as chosen in S1;
  - role/kind check, payload build and allow-list, rate ceiling, provider send
    with the existing backoff, outcome mapping (design D5).
- [x] 5.3 Logs (design D7): a per-boot HMAC fingerprint. No token, `kid`,
  ciphertext or count.
- [x] 5.4 Fast tests (no sockets, fake providers):
  - `// spec: push-notifier/the-callers-socket-decides-what-it-may-send`;
  - `// spec: push-notifier/the-notifier-retries-and-reports-one-outcome`
    (429 then OK, 5xx exhausted gives RETRY_LATER, invalid token, no credentials
    gives REJECTED);
  - `// spec: push-notifier/notifier-logs-name-no-token` (captured log has no
    token);
  - `// spec: push-notifier/notifier-is-the-only-holder-of-push-credentials`
    (refuses loose modes).
- [x] 5.5 One end-to-end test that starts real sockets and fake APNs/FCM servers:
  - `// spec: push-notifier/one-send-call-over-local-sockets` (a send arrives, no
    TCP listener);
  - `// spec: push-notifier/the-notifier-never-learns-why` (the request decodes
    to a token and a payload only).

## 6. Chat server
- [x] 6.1 Server: replace `PushProvider`/`LoggingProvider` with
  `Arc<dyn push::Notifier>`, keep `PingLimiter`. `Sent` counts as sent,
  `TokenInvalid` clears the token, everything else is a dropped wake.
- [x] 6.2 Config: `[notifier] socket`, logged at startup. Remove `--push`, and
  make the server exit with a clear message if it is given.
- [x] 6.3 Tests:
  - `// spec: server-runtime/wake-pings-go-through-the-notifier`: a fake notifier
    on a temp socket receives `WakePayload{queued}` for an offline device;
    `TOKEN_INVALID` clears the token; `--push` is refused.
  - `// spec: push-notifier/callers-degrade-when-the-notifier-is-down`: no
    socket, then the message is accepted and queued and the wake is dropped.
  The existing wake-policy tests stay green unchanged.

## 7. Token handles
Deferred (owner, 2026-12-19; design D9). No tasks: the notifier passes tokens
through.

## 8. Deploy (`deploy/server/`)
- [x] 8.1 `vyajena-notify.service` (design D8): its user, state and runtime
  directories, the sandbox, loopback only, `Restart=always` and memory ceilings.
- [x] 8.2 `harden.sh`: create the `vyajena-notify` user and the groups
  `vyajena-notify-chat` (+ the chat server's user) and `vyajena-notify-game`
  (+ `refereed` when `REFEREE=yes`).
- [x] 8.3 `push.toml` moves to `/etc/vyajena-notify/push.toml` (add the socket
  fields). `config.toml` template: `[notifier] socket`. `vyajena.service`: drop
  `--push`, add `After=`/`Wants=vyajena-notify.service`.
- [x] 8.4 `deploy.sh`:
  - install the notifier, copy `~/.vyajena-push/` into its folder, start it and
    wait for both sockets;
  - then restart the chat server and run the health check;
  - then remove the old credentials folder;
  - `--rollback` installs the credentials into the old folder again and stops
    the notifier;
  - `build.sh` builds `vyajena-notify` for arm64.
- [ ] 8.5 The host hardening check covers the notifier's unit, the modes, and
  that the chat user cannot read the credentials or open `game.sock`. If PR #191
  moves the check out of the repo, put these rules where it lands.
  PR #191 moved it to the owner's private `~/.vyajena-relay/check.sh`: the rules
  are handed to the owner with the PR; the owner adds them.
- [x] 8.6 `shellcheck deploy/server/*.sh` is clean. Test against a local
  multi-unit setup, never the real server.
- [x] 8.7 Update `CLAUDE.md`'s layout and commands, `README`, and
  `docs/architecture-decisions.md` (push section: the notifier is the sole key
  holder, and policy stays with callers).

## 9. Validate and hand over
- [x] 9.1 `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets
  -- -D warnings`, `cargo fmt --check`, `buf lint`,
  `openspec validate notifier-service --strict`.
- [ ] 9.2 Owner demo sign-off, then the owner-approved server deploy (design D8),
  then a wake checked on one iPhone and one Android phone.
