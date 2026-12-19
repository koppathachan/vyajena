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
- Token handles (D9: deferred, owner 2026-12-19).
- Building `RemoteNotifier` (D11 designs it; no tasks here).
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
- Callers depend on the `Notifier` trait (D11), never on a transport. The chat
  server and `refereed` get one `Arc<dyn Notifier>` at start, chosen by config.

Rejected:
- **Crate only, linked into both callers.** Two processes would hold the keys,
  which is worse than today.
- **Notifier on another host, now.** It costs a VM, mTLS and owner `gcloud`
  approval, for no privacy gain while one owner runs everything. D11 designs it
  as a later, config-selected implementation; it is not built in this change.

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
- As defence in depth, the notifier would also read the peer's uid with
  `SO_PEERCRED` and refuse a uid not configured for that socket. **Spike S1**
  checks this, because `PrivateUsers=yes` may map other services' uids to
  `nobody` inside the notifier's namespace. If it does, the notifier keeps
  `PrivateUsers=no` (all other hardening stays) or drops the uid check and
  relies on the socket permissions alone. Record the result here.
- Rejected: loopback TCP plus a bearer secret. Any local process could reach
  the port, and the secret would live in two configs.

**Spike S1 (before any socket code):** on the host's systemd version, with both
units sandboxed as specified (`ProtectSystem=strict`, `PrivateUsers=yes`, the
`IPAddress*` rules), confirm that:
1. `vyajena` can connect to `chat.sock` but not `game.sock`;
2. `refereed` can connect to `game.sock` but not `chat.sock`;
3. what `SO_PEERCRED` reports inside the notifier.

Result (2026-12-19, Debian trixie, systemd 257.13, all three units with the
full `vyajena.service` sandbox; the spike is deleted):

- **The notifier cannot give its own socket a group.** Bound by the notifier
  in its `RuntimeDirectory`, `chgrp` to `vyajena-notify-chat` fails with `EPERM`
  (the `~@privileged` system call filter and the user namespace). The sockets
  stay in the notifier's own group, so neither caller can connect.
- **systemd socket units work.** `vyajena-notify-chat.socket` and
  `vyajena-notify-game.socket` (`SocketUser=vyajena-notify`,
  `SocketGroup=vyajena-notify-<role>`, `SocketMode=0660`, `DirectoryMode=0751`,
  `FileDescriptorName=<role>`) are made by PID 1 outside the sandbox and passed
  to the notifier (`Sockets=`):
  1. `vyajena` connects to `chat.sock`; `game.sock` gives `EACCES`;
  2. `refereed` connects to `game.sock`; `chat.sock` gives `EACCES`.
  This holds with `PrivateUsers=yes` on the callers: inside their namespace
  their supplementary group shows as 65534, but the kernel checks the real gid.
- **`SO_PEERCRED` is useless under `PrivateUsers=yes`:** the notifier sees
  uid/gid 65534 for every caller. With `PrivateUsers=no` it sees the real uid.

Choice: **socket units, `PrivateUsers=yes` kept, no uid check.** The socket
file's group, set by systemd, is the only authorization; the notifier keeps the
same sandbox as every other unit. The notifier's config therefore has socket
paths (used only when it runs without systemd: local runs and tests) and no
allowed uids. The spec's requirements are unchanged: the sockets are still
`/run/vyajena-notify/{chat,game}.sock`, mode 0660, one group each.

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
  holding the credentials, its two sockets from `vyajena-notify-chat.socket` and
  `vyajena-notify-game.socket` in `/run/vyajena-notify` (mode 0751; spike S1),
  and the same sandbox as `vyajena.service`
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
  It installs the credentials from `~/.vyajena-push/`, as every deploy does.
- **No state of its own:** the notifier's state directory holds only the
  credentials `deploy.sh` installs. Rate counters and the log fingerprint key
  live in memory. A redeploy or a fresh host loses nothing.
- **Hardening check:** the host check gains the notifier's unit settings, the
  credentials' modes, and a probe that the chat user cannot read
  `/var/lib/vyajena-notify/` or open `game.sock`. If PR #191 moves the check out
  of the repo, these rules go wherever it lands.
  PR #191 did: the check is the owner's private `~/.vyajena-relay/check.sh`,
  outside the repo. The rules for it are handed to the owner with this change's
  PR (no file in the repo holds them).

### D9 — Token handles: deferred (accepted, owner 2026-12-19)

Question: should the notifier keep a `handle → token` table, so callers store
only opaque handles and the chat DB and the referee store hold no push tokens?

What a leaked push token is worth, with handles or without:
- **It cannot push.** Sending needs the APNs key or the FCM service account,
  which only the notifier holds. A token alone sends nothing.
- **It is a stable per-install id.** Apple or Google can link it to the device
  and its account on a legal request. Inside our own data it links little: the
  chat DB already names its users and devices directly.

- **For handles:**
  - Tokens sit in one store, not three. A leak of the chat DB or the referee
    store alone, without the notifier's store, carries no token (the L9 case in
    `game-push-design.md`).
  - A compromised caller can still send allow-listed pushes, but it cannot
    collect tokens to correlate with Apple or Google.
- **Against handles:**
  - Every caller store sits on the same host as the notifier's store. A host
    compromise gets both, and joining a handle to its token is one lookup.
  - The notifier becomes stateful: a store, a schema, `Register`/`Forget` RPCs.
    If that store is lost, every handle dies until each device reconnects and
    registers again, and game pushes stop until each device re-seals its
    registration to the referee.
  - It binds caller data to one notifier instance. A stateless, pass-through
    notifier is what makes D11 a config switch: `LocalSocketNotifier` and
    `RemoteNotifier` are interchangeable with no data to move. With handles,
    switching means migrating the table or re-registering every device.
- **Decision: defer** (the recommendation, accepted by the owner 2026-12-19). The gain covers only a partial leak of one
  caller store, and such a leak already exposes more than the token. The cost is
  a stateful notifier and a harder D11 switch. Build pass-through now. `Target`
  is a oneof, so adding `handle = 2` later breaks nothing.
- **Revisit when:**
  - a caller's store is ever kept or copied off the host;
  - or a `RemoteNotifier` (D11) is run by an operator other than the callers'.
    Then handles keep tokens at rest with the notifier alone; design them with
    that switch's migration.
- A later change that adds handles would add this requirement to
  `push-notifier`: *"Notifier issues token handles: the notifier SHALL return an
  opaque random handle for a registered token, SHALL accept that handle as a
  `Target`, and no caller SHALL store the token."*

### D10 — Failure modes

| Failure | Chat server | Referee |
|---|---|---|
| Notifier down / socket missing | `send` returns `NotSent`; the server counts a dropped wake. The sweep's catch-up pings send the wake once it is back. Messages are never lost; only the alert is late. | Retries `MY_TURN` pushes, drops `EVERY_MOVE` (`referee-game-push` D8) |
| `RETRY_LATER` | a dropped wake (as today on overload) | as above |
| `TOKEN_INVALID` | clears the token (unchanged) | deletes that registration |
| `REJECTED` | logged at `warn`; a bug, never retried | same |
| Credentials missing for a platform | `REJECTED(NO_CREDENTIALS)`: the platform's sends are skipped, as today's logging fallback | same |
| Notifier crash | systemd restarts it in about 2 s | same |

The notifier refuses to start if the credentials folder or a key file is not
owner-only (today's check, moved).

### D11 — Callers depend on a `Notifier` trait; config picks the transport

The `push` crate exports the interface every caller uses:

```rust
#[async_trait]
pub trait Notifier: Send + Sync {
    async fn send(&self, target: Target, payload: Payload) -> SendResult;
}
```

`SendResult` is `Sent`, `TokenInvalid`, `RetryLater(Duration)`, `Rejected(reason)`
or `NotSent` (the transport failed: unreachable, refused, past
`NOTIFY_CALL_TIMEOUT`). Callers never see a socket, channel or certificate.

| Implementation | Status | Transport | Role from |
|---|---|---|---|
| `LocalSocketNotifier` | built here | gRPC over `chat.sock` / `game.sock` | the socket file's group, plus `SO_PEERCRED` (D2) |
| `RemoteNotifier` | **designed, not built** | gRPC over mutual TLS to a notifier on another host | the caller's pinned TLS key |
| `LoggingNotifier` | built here | none; logs and answers `Sent` | n/a (tests, local runs, the review server) |

- The chat server's existing `PushProvider` and `LoggingProvider` are replaced by
  `Arc<dyn Notifier>` and `LoggingNotifier`. Its wake policy does not change.
- **Config picks one**, in `config.toml` and `refereed.toml`:
  - `[notifier] socket = "<path>"` gives `LocalSocketNotifier`;
  - no `[notifier]` section gives `LoggingNotifier`;
  - `[notifier] endpoint = ...` is the `RemoteNotifier` shape below. Until it is
    built, the caller refuses to start with it and says the remote notifier is
    not built. Both `socket` and `endpoint` together also refuse to start.
- There is no automatic fallback between implementations. A down notifier is
  `NotSent` (D10), never a switch to another one.
- The same `notify.proto` and the same `Send` serve both transports. The rules
  for payloads, allow-list, rate ceilings, logs and "never learns why" do not
  depend on the transport.

#### The remote option (designed, not built; no tasks in this change)

Useful when the notifier must run apart from the callers: on a separate host,
or later behind `push-across-operators`.

- **Listener:** the notifier serves `Notifier` on a dedicated TLS port, not the
  chat server's port, and never through the relay used by devices. Only the
  callers' hosts may reach it (host firewall).
- **Auth: mutual TLS with pinned raw keys, no CA.**
  - The caller pins the notifier's TLS public key in its config, as devices pin
    the server. A mismatch refuses the connection.
  - The notifier config holds a table `caller public key → role`. A caller that
    has a federation identity (the chat server, `refereed`) uses that identity
    key as its TLS client key, so the table names federation identities. No
    second identity is issued.
  - Pinned keys carry no expiry. Rotation lists the old and new key for one
    role until the caller has switched.
- **Role binding, equal to the sockets:**
  - one key maps to exactly one role, as one socket is one role;
  - a key listed for two roles, or an unknown key, refuses the handshake;
  - the TLS handshake replaces the filesystem check, and the verified client key
    replaces `SO_PEERCRED`;
  - the role/kind check, payload allow-list and rate ceilings then run unchanged,
    keyed by role.
- **What the remote notifier learns:** the same as the local one (tokens,
  payload kind, sizes, timing, the caller's role) and the caller's network
  address. It still never learns why. A network observer sees only TLS sizes and
  timing. If another operator runs it, that operator holds the tokens; see D9.
- **Failure modes:**

  | Failure | Caller sees | Caller does |
  |---|---|---|
  | Notifier host unreachable, partition, DNS | `NotSent` | as D10 "notifier down" |
  | Notifier key does not match the pin | `NotSent`, logged at `error` | as down; never connects unpinned |
  | Caller key not in the table, or in two roles | handshake refused, `NotSent` | logged at `error`; config bug |
  | Slow link past `NOTIFY_CALL_TIMEOUT` | `NotSent` | as down; the notifier may still deliver once (pushes are idempotent per collapse id) |
  | Notifier overloaded or over a ceiling | `RetryLater` | as D10 |
  | Rotation half done | old key still listed | no outage |

- **Building it later** needs a change of its own: the listener, the key table,
  the firewall and deploy steps, and the owner's approval of any new host.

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

1. Land the `push` crate (a pure move) and the `Notifier` trait with
   `LocalSocketNotifier` and `LoggingNotifier`, the server still on `--push`: no
   behaviour change.
2. Land the notifier and the deploy scripts. Test them against local sockets.
3. Owner demo sign-off, then one server deploy (D8), which drops `--push`.
4. `referee-game-push` builds on the game socket afterwards.

Rollback: `deploy.sh --rollback` (D8).

## Open Questions

No owner decisions remain open (D9 deferred, owner 2026-12-19).

- D11, `RemoteNotifier`: designed, not built. A later change builds it.
- Spike S1: done (D2): socket units, no uid check.
