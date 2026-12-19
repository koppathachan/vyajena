## Context

`server/src/push` already splits cleanly into **delivery** (keys, APNs/FCM
clients, JWT, retries, the payload builder and its allow-list, the egress proxy)
and a thin seam to **policy** (`PushProvider::wake`). Policy (whom to wake, when,
how often) sits in the messaging and sweep code and stays there.

The owner decided (2026-12-19), after the comparison in `game-push-design.md`
Parts 2–3:

- one loopback notifier daemon on the host, `vyajena-notify`, built on a shared
  crate lifted from `server/src/push`;
- it is the only holder of the APNs and FCM keys;
- it owns payload allow-listing, sending and retries;
- callers decide whom to wake, and the notifier never learns why;
- callers are the chat server (today's `ping_offline` wakes) and `refereed`
  (sealed game pushes, change `referee-game-push`).

What this buys, stated honestly:

- **Blast radius.** A chat-server or referee RCE can send only allow-listed
  payloads, at capped rates. It cannot read the keys or push arbitrary text.
- **One key holder** once the referee pushes, instead of two.
- **No privacy gain against the operator.** The same owner runs every process
  on the same host. The chat server still knows whom it wakes. This change does
  not claim otherwise.

## Goals / Non-Goals

**Goals**
- Keys readable by one process only.
- A closed interface: two payload kinds, nothing else expressible.
- The chat wake stays byte-identical on the wire to Apple and Google.
- A referee can push sealed game payloads without keys or egress of its own.

**Non-Goals**
- Moving any wake policy into the notifier.
- Token handles (D9, an open owner decision; recommended deferred).
- `push-across-operators` (parked). The notifier is its natural endpoint later,
  behind the chat server.
- The review server: it keeps the logging provider and no push.

## Decisions

### D1 — A loopback daemon built on a shared crate

```mermaid
flowchart LR
  subgraph host["Host (one operator)"]
    chat["vyajena (chat server)<br/>policy: backlog, mute,<br/>channels, sweep, PingLimiter<br/>tokens: devices.push_token"]
    ref["refereed<br/>policy: turn, setting<br/>tokens: sealed registrations"]
    notify["vyajena-notify<br/>keys (.p8, FCM SA)<br/>allow-list, retries,<br/>rate ceilings"]
    egress["vyajena-egress<br/>CONNECT proxy"]
    chat -- "chat.sock: Send(Wake)" --> notify
    ref -- "game.sock: Send(Sealed)" --> notify
    notify --> egress
  end
  egress --> apns["APNs"]
  egress --> fcm["FCM"]
```

- `push` (library crate) holds what `server/src/push` holds today, plus the new
  `Sealed` payload kind (D4). Its unit tests move with it.
- `notifier` (binary crate, `vyajena-notify`) wraps `push` in the gRPC service.
- The server keeps the `PushProvider` trait. It gains `NotifierProvider`, which
  calls the notifier, and keeps `LoggingProvider` for tests, local runs and the
  review server.

Rejected:
- **Crate only, linked into both callers.** Two processes would hold the keys,
  which is worse than today.
- **Notifier on another host.** It costs a VM, mTLS and owner `gcloud` approval,
  for no privacy gain while one owner runs everything.

### D2 — Unix sockets, one per caller role; authorization by the filesystem

- The notifier listens on two Unix sockets in `/run/vyajena-notify/` (its
  `RuntimeDirectory`), and on nothing else:
  - `chat.sock`: owner `vyajena-notify`, group `vyajena-notify-chat`, mode 0660.
    The chat server's user is the group's only member.
  - `game.sock`: group `vyajena-notify-game`, mode 0660. `refereed` is the only
    member.
- **The socket a connection arrives on is the caller's role.** The kernel checks
  the socket file's permissions at `connect()`, so no shared secret exists to
  leak or rotate.
- As defence in depth, the notifier also reads the peer's uid with
  `SO_PEERCRED` and refuses a uid not configured for that socket. **Spike S1**
  checks this, because `PrivateUsers=yes` may map other services' uids to
  `nobody` inside the notifier's namespace. If it does, the notifier keeps
  `PrivateUsers=no` (all other hardening stays) or drops the uid check and
  relies on the socket permissions alone. Record the result here.
- Rejected: loopback TCP plus a bearer secret. Any local process could reach
  the port, and the secret would live in two configs and in backups.

**Spike S1 (before any socket code):** on the host's systemd version, with both
units sandboxed as specified (`ProtectSystem=strict`, `PrivateUsers=yes`, the
`IPAddress*` rules), confirm that:
1. `vyajena` can connect to `chat.sock` but not `game.sock`;
2. `refereed` can connect to `game.sock` but not `chat.sock`;
3. what `SO_PEERCRED` reports inside the notifier.
Result: *pending*.

### D3 — One RPC; the request says nothing about why

`proto/vyajena/v1/notify.proto`:

```proto
service Notifier {
  rpc Send(SendRequest) returns (SendResponse);
}
message SendRequest {
  Target target = 1;
  oneof payload { WakePayload wake = 2; SealedPayload sealed = 3; }
}
message Target {
  oneof to { PushToken token = 1; }        // room for a handle (D9)
}
message WakePayload  { uint32 queued = 1; }  // the chat wake, unchanged
message SealedPayload { bytes kid = 1; bytes ciphertext = 2; }
message SendResponse {
  SendOutcome outcome = 1;
  google.protobuf.Duration retry_after = 2;  // RETRY_LATER only
  RejectReason reason = 3;                   // REJECTED only
}
```

- No user, device id, group, sender, conversation or reason field exists. A
  caller cannot tell the notifier why, so the notifier never knows. This is
  enforced by the type, not by a check.
- `PushToken` is reused from `devices.proto`.
- The package stays `vyajena.v1`, as the owner asked (a proto under
  `proto/vyajena/v1/`). The file header says it is host-internal: never routed
  through the relay, never served on the server's TLS port, never called by a
  device or a peer.
- `pbgen` writes the server stubs into `notifier/src/pb.rs` and the client stubs
  into `push/src/pb.rs`, which the server and `refereed` use. Nothing goes into
  `client/src/pb.rs`.

### D4 — The allow-list is the payload type

The notifier builds every provider body itself, from the request's typed
payload. Callers never send JSON.

| Kind | Role | APNs | FCM |
|---|---|---|---|
| `Wake{queued}` | chat | today's body: alert "New message", `sound`, `mutable-content`, `queued` (≥ 1), collapse-id `wake` | today's body: data `wake=1`, HIGH, ttl, collapse `wake` |
| `Sealed{kid, ciphertext}` | game | alert body "Game update" (fixed), `sound`, `mutable-content`, `k` = base64url(kid), `e` = base64url(ciphertext), collapse-id `game` | data `g` = base64url(ciphertext), `k` = base64url(kid), HIGH, ttl, collapse `game` |

- `kid` is exactly `SEALED_PUSH_KID_BYTES` (8). `ciphertext` is exactly
  `SEALED_PUSH_CIPHERTEXT_BYTES` (`protocol::push_notifier`; the sender pads, so
  every game push has the same size). Any other length is `REJECTED`.
- The `is_wake_only` check grows into `is_allowed(kind, body)`: each kind has its
  own closed set of leaf paths and fixed strings. The only free strings are the
  token, `k` and `e`, and those must decode to the exact lengths above.
- The collapse ids differ, so a game push never replaces a chat "New message",
  and the reverse.
- The fallback text "Game update" is a constant, shown only if the device cannot
  open the payload. Its rule (an encrypted referee payload) is the
  `referee-game-push` invariant. This change only carries the bytes.

### D5 — Retries and outcomes

- The notifier does the 429/5xx backoff with today's `Options`: 1 s base,
  doubling, 3 retries, 60 s `max_wait`. It also keeps the APNs
  sandbox-then-production fallback for Xcode tokens.
- Outcomes:
  - `SENT`;
  - `TOKEN_INVALID`: the platform says the token is dead. The caller deletes it;
    the chat server clears `devices.push_token` as today;
  - `RETRY_LATER{retry_after}`: overload past `max_wait`, a rate ceiling, or the
    provider unreachable;
  - `REJECTED{reason}`: role not allowed for this kind, payload outside the
    allow-list, an unknown platform, or no credentials for that platform.
    Callers log it and never retry.
- Callers give each call a deadline of `NOTIFY_CALL_TIMEOUT` (70 s, above
  `max_wait`). They never call on a request path that a device waits on: the
  chat server already sends wakes off the write path.

### D6 — Rate ceilings are a backstop, not policy

Caller policy decides cadence. The chat server keeps `PingLimiter` (10 s per
message, 60 s per nudge); the referee has its own (`referee-game-push` D8). The
notifier adds hard ceilings that a compromised caller cannot exceed:

- per token, per role: `NOTIFY_TOKEN_PER_MINUTE` (12) and `NOTIFY_TOKEN_PER_HOUR`
  (240);
- per role, all tokens: `NOTIFY_ROLE_PER_MINUTE` (600).

A send over a ceiling answers `RETRY_LATER`. The ceilings sit well above what a
correct caller sends: a chat device gets at most 6 message pings a minute.
Limits are held in memory only, keyed by a per-boot HMAC of the token (D7).

### D7 — Logs name no token

- Each send logs the role, platform, kind, outcome, and a token fingerprint: the
  first 8 hex digits of HMAC-SHA256(per-boot random key, token). That is enough
  to correlate within one run and useless across runs or hosts.
- Never logged: tokens, `kid`, ciphertext, `queued`.
- The chat server still logs its redacted device id, as today.

### D8 — Deploy

```mermaid
sequenceDiagram
  participant Mac as deploy.sh (Mac)
  participant Host
  Mac->>Host: install vyajena-notify binary, unit, /etc/vyajena-notify/push.toml
  Mac->>Host: create user vyajena-notify, groups -chat/-game, add vyajena (and refereed if REFEREE=yes)
  Mac->>Host: copy ~/.vyajena-push/* to /var/lib/vyajena-notify/push (0700/0600)
  Mac->>Host: start vyajena-notify, wait for both sockets
  Mac->>Host: install vyajena.service (no --push) and config [notifier]
  Mac->>Host: restart vyajena, health check
  Mac->>Host: remove /var/lib/vyajena/push
```

- **Unit `vyajena-notify.service`:** `User=vyajena-notify`, `StateDirectory`
  holding the credentials, `RuntimeDirectory=vyajena-notify` (mode 0751) for the
  sockets, and the same sandbox as `vyajena.service`
  (`IPAddressAllow=localhost`, `IPAddressDeny=any`). Its only way out is the
  egress proxy on loopback. `Restart=always`. `MemoryMax` is small (64M).
- **`vyajena.service`:** `--push` is dropped. `config.toml` gains
  `[notifier] socket = "/run/vyajena-notify/chat.sock"`. The unit gets
  `After=vyajena-notify.service` and `Wants=`, not `Requires=`: the chat server
  runs without the notifier (D10).
- **`push.toml`** moves to `/etc/vyajena-notify/push.toml`, with the same fields.
- **Rollback (`deploy.sh --rollback`):** the previous server binary needs
  `--push` and the old credentials path. Rollback re-copies `~/.vyajena-push/` to
  `/var/lib/vyajena/push/`, installs the previous unit and stops the notifier.
  The Mac copy is the source of truth, so nothing is lost.
- **Backup:** the notifier stores nothing that is not on the Mac already
  (`~/.vyajena-push/`), so `backup.sh` does not copy its state.
- **Hardening check:** the host check gains the notifier's unit settings, the
  credentials' modes, and a probe that the chat user cannot read
  `/var/lib/vyajena-notify/` or open `game.sock`. If PR #191 moves the check out
  of the repo, these rules go wherever it lands.

### D9 — Token handles: OPEN, for the owner (recommendation: defer)

Question: should the notifier keep a `handle → token` table, so callers store
only opaque handles and the chat DB, the referee store and their backups hold no
push tokens?

- **For:** a backup copy alone (the L9 leak in `game-push-design.md`) no longer
  holds tokens. Tokens are a stable per-install id.
- **Against, for now:**
  - The push keys already sit on the same Mac as the backups
    (`~/.vyajena-push/`). An attacker with the Mac gets both, handles or not.
  - Linking a handle to a token is one join across two local stores on the same
    host.
  - It adds a `Register`/`Forget` RPC pair and a notifier store. That store's
    loss turns every handle dead until each device reconnects and registers again.
  - `host-data-encryption` (planned) addresses backups more broadly.
- **Recommendation: defer.** Build pass-through now. `Target` is a oneof, so
  adding `handle = 2` later breaks nothing. Revisit if backups ever leave the
  Mac, or with `host-data-encryption`.
- If the owner approves it, add this requirement to `push-notifier`:
  *"Notifier issues token handles: the notifier SHALL return an opaque random
  handle for a registered token, SHALL accept that handle as a `Target`, and no
  caller SHALL store the token."* Its tasks become section 7 of `tasks.md`.

### D10 — Failure modes

| Failure | Chat server | Referee |
|---|---|---|
| Notifier down / socket missing | `NotifierProvider` returns `Dropped`. The sweep's catch-up pings send the wake once it is back. Messages are never lost; only the alert is late. | Retries `MY_TURN` pushes, drops `EVERY_MOVE` (`referee-game-push` D8) |
| `RETRY_LATER` | `Dropped` (as today on overload) | as above |
| `TOKEN_INVALID` | clears the token (unchanged) | deletes that registration |
| `REJECTED` | logged at `warn`; a bug, never retried | same |
| Credentials missing for a platform | `REJECTED(NO_CREDENTIALS)`: the platform's sends are skipped, as today's logging fallback | same |
| Notifier crash | systemd restarts it in about 2 s | same |

The notifier refuses to start if the credentials folder or a key file is not
owner-only (today's check, moved).

## Risks / Trade-offs

- [Socket permissions under the sandbox behave differently than expected] →
  Spike S1 comes before the socket code.
- [A second deploy step on the host] → `deploy.sh` does it in one run. Rollback
  is scripted, and the Mac keeps the keys.
- [The notifier is a single point of failure for alerts] → the chat server
  degrades to sweep catch-up. Delivery itself never depends on push.
- [Extracting the crate changes behaviour] → it is a move, not a rewrite. The
  existing provider, payload and allow-list tests must pass unchanged in `push/`.

## Migration Plan

1. Land the `push` crate (a pure move) and `NotifierProvider` with the server
   still on `--push`: no behaviour change.
2. Land the notifier and the deploy scripts. Test them against local sockets.
3. Owner demo sign-off, then one server deploy (D8), which drops `--push`.
4. `referee-game-push` builds on the game socket afterwards.

Rollback: `deploy.sh --rollback` (D8).

## Open Questions

- D9, token handles: owner (recommendation: defer).
- Spike S1 result.
