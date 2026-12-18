# Exploration — multi-server & federated vyajena2 (multi-server, co-admin, server-to-server)

Explore-mode artifact (skill `openspec-explore`). **Thinking, not implementation.**
Moved from `openspec/changes/multi-tenant-server/` to `docs/` on 2026-12-17 (owner):
it is background, not a change. The decision log below stops at 2026-12-07. Where it
disagrees with the changes listed next, the changes win.

## Status (2026-12-17)

| Topic (section) | Where it went | State |
|---|---|---|
| Process per server, one host trust domain (§3, OQ-E) | `server-instances` (#149) | Built; live from server 0.10.0 |
| Co-admins, Model A (§4) | change `co-admins` | Ready to build after `tls-key-rotation` |
| Federation F1 (§5, §6) | change `server-federation` (#148, #151) | Built, parked until a second real server |
| A link following a peer's TLS key rotation | change `tls-key-rotation` §7 | Builds next |
| Push across operators (§13, OQ-F8) | change `push-across-operators` | Parked with federation |
| White-label artifact (§14, OQ-G3) | change `white-label-artifact` | Parked until a second publisher |
| Server display name | change `server-display-name` | Ready to build |
| Several servers in one install | change `multi-account-install` | Parked |
| Own vs shared relay (§8; self-hostable D5) | README "Run your own server" | Settled: either; owner confirmed 2026-12-17 |
| Hard max lobby size (§7, OQ-L1) | none | Open; a measurement task |

- Started: 2026-12-05 · last updated: 2026-12-07 (owner working session)
- Baseline read: `origin/main` @ `1c56539` (#107)
- Sources of truth: `docs/architecture-decisions.md`, invariants in
  `openspec/config.yaml`, `server/` (`runtime/config.rs`, `runtime/bootstrap.rs`,
  `main.rs`, `membership/group.rs`), `protocol/src/group_membership.rs`,
  `protocol/src/wire_transport.rs`, `proto/vyajena/v1/`, `deploy/server/` +
  `deploy/relay/`.
- Prior thinking folded in: the review-server decision (reviewer *is* the review
  server's admin; "configs are identical and we are not creating vulnerabilities",
  2026-11-16) and the `self-hostable` finding (the published app is already
  operator-agnostic at runtime; the invite carries relay address + `server_id` +
  TLS pin).

> **Terminology (owner, 2026-12-06):** "server" is the generic unit, everywhere.
> "host" refers *only* to the owner's own deployment. This is a generic solution to
> be deployed anywhere. What the first draft called a "tenant" is just **a server
> instance** — one process, one `server_id`, one DB, one key set, one relay.

---

## 0. TL;DR

vyajena2 already proves the model: the **store-review server is a second,
fully-isolated server instance** of the same binary (own `server_id`, admin,
SQLite, keys, process, relay port). "Multi-server on one box" is therefore a
packaging problem, not a crypto problem — **process per server** keeps every
invariant verbatim.

The owner has now scoped in **two independent admins talking across servers** —
i.e. **federation** (server-to-server), reached by an **admin-to-admin handshake**,
plus **co-admins** on a single server. This document captures the model the owner
and this session worked out, and lists what's still open.

```
   isolation   = process per server         (DECIDED)
   admins      = server-admin + group-admin, owner promotes (Model A)   (DECIDED)
   federation  = F1 "home server owns the group", bidi server↔server link (DECIDED)
   limits      = discussed as architecture/code, not infrastructure      (DECIDED)
```

---

## 1. Baseline: "single-everything" today (unchanged facts)

```
                 ONE relay VM (Mumbai)                 ONE server box (home)
            ┌──────────────────────────┐        ┌────────────────────────────┐
 devices─443▶│ rathole (dumb TCP)       │        │ ONE server process (tonic)  │
 (TLS pinned)│  svc "vyajena" :443 ─────┼──tnl──▶│  loopback :SERVER_PORT      │
            │  svc "review"  :REVIEW ──┼──tnl──▶│  (2nd process, loopback)    │
            │  tunnel bind :TUNNEL     │        │  /var/lib/vyajena/*.sqlite  │
            └──────────────────────────┘        └────────────────────────────┘
              routing = PORT, TLS ends on the box
```

Verified in code (not just docs):

- **`server_id` is fixed at first start**, baked into the DB, every device
  certificate, and the server's own MLS external-sender credential
  (`runtime/config.rs`; `deploy/server/config.toml`: *"a domain the owner holds, so
  it stays unique if servers ever federate"*). User ids are `<username>@<server_id>`.
- **One admin per process** (`admin_username`, bootstrap gates on "no active admin",
  `runtime/bootstrap.rs`).
- **One admin per group**: group-context extension `0xF0A1` carries exactly one
  admin user id (`protocol/src/group_membership.rs:66`); `Committer.is_admin` is a
  single `bool`.
- **Relay routes by PORT, not SNI** (`deploy/relay/server.toml`); TLS ends on the
  box, client-pinned; no CA, no SNI, no hostnames.
- **No `tenant_id` in the schema** — every table is implicitly one-server.
- **Published app is operator-agnostic** (`self-hostable`): paste any invite, the
  install points at that server. The invite is the trust anchor (`InvitePayload`:
  relay address, `tls_spki_sha256`, code, `user_id` → `server_id`).
- **Wire ceilings** (all in `protocol/src/wire_transport.rs`, one place, shared by
  server + core, so raisable by editing `protocol/`):
  - `MAX_REQUEST_MESSAGE_BYTES` = **1 MiB** (the gRPC req/resp ceiling)
  - `MAX_HANDSHAKE_ENVELOPE_BYTES` = **256 KiB** (the Welcome/commit cap)
  - `MAX_APPLICATION_CIPHERTEXT_BYTES` = **64 KiB**

**Invariants that get stress-tested** (from `openspec/config.yaml`): strict epoch
(`max_past_epochs = 0`); commit authority (admin anything, else self-scope; server
*and* client both check); verify each leaf's device cert against the user's
**pinned identity key**; keys never leave the core; relay/server see ciphertext
only; `User ids are <username>@<server_id>`.

---

## 2. The model, as decided

Four axes, three now decided, one (federation) newly in-scope and worked out.

```
  A  isolation on one box     → process per server            DECIDED (§3)
  B  across many boxes        → one relay per server + DNS     DECIDED-ish (§8)
  C  admins                   → server-admin + group-admin (A) DECIDED (§4)
  D  identity @ scale         → server_id globally unique      DECIDED (§6)
  E  federation (NEW)         → F1 home-server, bidi link      DECIDED (§5)
```

Cross-cutting: **protocol vs infrastructure vs artifacts** (§14) — the layering that
lets a true self-hoster run their own published app and still federate.

---

## 3. Isolation — process per server (DECIDED)

A server instance = one OS process with its own `server_id`, DB file, key dir,
config, and relay. This is exactly today's review-server pattern, generalised.

Rejected alternatives and why:

| Model | Verdict | Reason |
| --- | --- | --- |
| **Process per server** | ✅ chosen | proven (review server); every invariant unchanged; OS-level blast radius; a server = a portable directory (DB+keys+config) |
| DB-file per server, one process | ✗ | one panic takes all down; a router is new trusted code |
| One DB, `server_id` column | ✗ | one missing `WHERE server_id=` = cross-server leak; all keys in one process |

**Blast radius guarantees the owner required (2026-12-06):**

```
  one server CRASHES      → only that server's users affected (separate process)
  one server COMPROMISED  → only that server's users affected (separate process,
                            separate keys; content is E2EE regardless)
```

OS-level isolation (separate process, separate system user + systemd sandbox per
server, separate key dir) is what delivers both. Scaling = a templated systemd unit
(`vyajena@<name>.service`) + a data dir + a relay per server. **No server code
change for the single-box multi-server case.**

### Trust boundary — one box, one host trust domain (scenario 1)

Multiple admins on one host is **scenario 1: one trusted host (the host owner), one
independent server instance per admin.** Process-per-server isolates **crash and
process-level compromise** between servers; it does **not** hide a server from the
box's root/host. For any co-located server the host can read its DB (metadata —
memberships, timing, device lists) and its `key_dir` (→ impersonate that server, issue
external-sender Removes, DoS it). The host **cannot** read message content — E2EE, keys
never leave the client core.

```
  trust host  →  co-location is fine; worst a bad host does = impersonate + metadata
                 + DoS, NEVER decrypt. Only the host provisions servers (OQ-E).
  distrust    →  NOT a one-box problem. One box = one host trust domain.
                 → separate boxes + federation (§5, §8), not co-location.
```

Co-location consolidates **one operator's** servers; federation connects **different**
operators.

---

## 4. Admin model — two tiers, owner-promoted (DECIDED, Model A)

Two roles, by scope. Only admins create groups. Groups are **member-private**.

```
   SERVER ADMIN   scope = the whole server
                  can: mint invites, create groups, remove users, FEDERATE
   GROUP ADMIN    scope = one group only
                  can: manage members / rename / close / moderate that group
```

Rules the owner set:

- **Only admins (server or group) create groups.**
- **Groups are member-private**: even another server admin cannot see a group's
  members (or content) unless they are *in* it. The server *process* still holds
  every group's public membership state (it is the membership authority), but the
  **admin role in the app** sees only groups it belongs to.
- **Roster editing = Model A (owner-admin promotes/demotes).** The bootstrap admin
  is the root; it promotes members to server-admin; a server admin appoints
  group-admins for groups. A compromised co-admin cannot rewrite the roster.

### Mechanics (small, no crypto-invariant change)

```
  group ctx 0xF0A1:  ONE id   →   a SET of admin ids (sorted, newline-joined)
  is_admin:          ==        →   admin_set.contains(committer.user)
  group-admin change: owner-admin issues a promote → an admin-set GCE commit
                     IN THAT GROUP only (epoch bump; reuses member→invite flow)
  server-admin change: a SERVER-STATE change — no group commit at all (see OQ-C3)
```

- **Pinned-key / credential checks:** untouched (each admin is a normal user with a
  pinned identity key and device certs).
- **Strict epoch:** untouched (an admin-set change is an ordinary commit; concurrent
  admins race + retry on `STALE_EPOCH`, exactly like multi-device admins today).
- **Server + client both check:** both switch `==` to `set.contains`.

### OQ-C3 — RESOLVED 2026-12-07: no roster sync (the two authorities are separate)

The question assumed a server-admin must appear in every group's `0xF0A1`. The code
shows they need not — so there is nothing to fan out.

Grounding (`protocol/src/group_membership.rs`):

- `check_commit_authority` derives `committer.is_admin` from **that group's own
  `0xF0A1`** (per-group, MLS-signed, client + server both verify) — authority inside a
  group is read only from the group's context.
- A `ProposalSender::Server` **Remove is always allowed** regardless of `is_admin` —
  the server already removes without any `0xF0A1` seat (today's inactive-device path).

So the two authorities stay separate and `0xF0A1` is never used for server-admins:

```
  GROUP ADMIN   0xF0A1 set, per-group, MEMBERS ONLY
                change it → a commit in THAT ONE group (no fan-out)
  SERVER ADMIN  a server-level role in SERVER STATE
                promote/demote → one server-state change, ZERO group commits
                powers (mint invite, create group, federate) enforced by the server
                "remove a user" → the existing external-sender Remove
                                  (ProposalSender::Server), no 0xF0A1 seat needed
```

- **No fan-out.** Promoting a server-admin writes one server record; it is never
  materialised into per-group rosters, so the "commit per group" cost does not arise.
- **Member-privacy preserved.** A server-admin is not injected as admin into groups
  they cannot see; they gain group-admin rights in a specific group *only* by being a
  member and being added to that group's `0xF0A1` (a normal local co-admin promotion).
- The §4 mechanics "one id → a SET" and the GCE promote commit apply to **group**
  admins; server-admin is server state, not a commit.

---

## 5. Federation — server-to-server (DECIDED: F1 + admin handshake)

The owner wants two independent admins to let their users communicate across
servers. In an E2EE/MLS system this means users on different servers sharing an MLS
group, with each server remaining authority for its own users.

### 5.1 The forced shape: one authority per group

MLS here has a single authority per group (one server orders commits, owns the
epoch and `server_seq`). Two servers cannot both order the same group without
split-brain. Therefore:

```
   F1  a shared group has a HOME server; the peer is a FORWARDER   ✅ chosen
   F2  two servers co-order one group (distributed consensus)      ✗ overkill
```

Hosting rules the owner set:

```
  shared group    → the CREATOR's server hosts
  cross-server DM → the INITIATOR's server hosts
```

### 5.2 The one rule that makes it intuitive

```
  A user ONLY ever talks to their OWN server (and its relay). Always.
  Crossing servers happens behind the curtain, server-to-server.
```

### 5.3 The admin-to-admin handshake = a server-level invite

Done once by the **server admins** (OQ-F4: owner-admin only), out of band:

```
  client → server:   InvitePayload  { relay_addr, tls_pin, code, user_id }
  server A ⇄ B:       FederationLink { peer_relay_addr, peer_server_pin,
                                       server_id, consent/scope }
```

Each server then **pins the other's server key** (like client TLS pinning — no CA)
and can dial the peer's existing relay. **No new relay is built for federation.**

```
   SERVER A ──dials──▶ RELAY B :443 ──tunnel──▶ SERVER B   (TLS pinned to B)
   SERVER B ──dials──▶ RELAY A :443 ──tunnel──▶ SERVER A   (TLS pinned to A)
   → kept as ONE long-lived BIDI link (linker dials; both sides push). (OQ-F5 resolved)
```

### 5.4 Message path — Alice@A DMs Bob@B (A initiated → A hosts)

```
   ┌── Alice's side ──┐      bidi link       ┌── Bob's side ──┐
   Alice's phone                              Bob's phone
        │                                          │
     RELAY A                                     RELAY B
        │                                          │
     SERVER A ◀════════ hosts the DM ═══════════▶ SERVER B
   (orders/epoch/queue)                       (forwards Bob's traffic,
                                               vouches "this is bob@B",
                                               triggers Bob's push, §13)
```

- **Alice → "hi":** phone → relay A → server A orders it → queues to Alice's other
  devices (via A) and pushes the ciphertext over the link to server B → B queues +
  wakes Bob → Bob's phone pulls it via relay B, decrypts.
- **Bob → "hey":** phone → relay B → server B forwards to server A → **A (the host)
  assigns `server_seq` and orders it** → delivered to Alice via A and to Bob's own
  other devices via B.

Even Bob's own message is ordered by A. Server B is a **forwarder + identity-voucher
+ push-trigger for its own user (the actual send is the publisher's, §13).** The
authority never splits.

### 5.5 Which relay does what

```
  Alice's phone ⇄ RELAY A        (her own — always)
  Bob's phone   ⇄ RELAY B        (his own — always)
  SERVER A→B    via RELAY B      (A dials B's relay)
  SERVER B→A    via RELAY A      (B dials A's relay)
```

### 5.6 Identity & trust across servers

- `user@server_id` already namespaces globally **iff `server_id` is globally
  unique** — federation now *requires* that (not just per-box). This is why
  `server_id` = a domain you own was the right call.
- Trust chain: Bob's client trusts B; via the A⇄B link it accepts A's assertions
  about `@A` users; Bob pins `alice@A`'s identity key on first sight (TOFU).
- **Residual risk = today's TOFU risk, federated.** Same future fix: out-of-band
  Q&A verification (`qa-verification`) works cross-server. No new crypto.

### 5.7 Isolation under a compromised peer (owner requirement, holds)

```
  compromised B CANNOT  read any group's content (E2EE — never holds keys)
  compromised B CANNOT  forge alice@A (that's A's key)
  compromised B CAN     lie about ITS OWN users (fake bob@B)  → contained to @B
  compromised B CAN     DoS its own side
```

Compromise stays inside the peer's own namespace; content secrecy is unconditional.

### 5.8 Cross-server co-admins compose

A shared group hosted on A may have `admin_set = { alice@A, bob@B }`. A checks every
commit and trusts `bob@B`'s certs because the A⇄B link vouches for `@B`. So a shared
group can be co-run by admins from both servers — the owner's "two admins allow
communication between their servers," fully expressed.

### 5.9 Federation decisions resolved (owner, 2026-12-06)

```
  OQ-F4  who may federate?        → owner-admin (server admin) only
  OQ-F5  link direction?          → ONE bidi link; linker dials; both push
  OQ-F6  host server offline?     → the DM/group stalls for all — ACCEPTED
  OQ-F7  push for a remote user?  → home server forwards a content-free wake to the
                                     publisher's push endpoint; see §13 (OQ-F8 RESOLVED)
```

---

## 6. Identity & `server_id` (DECIDED)

- `server_id` = fixed at first start, baked into certs + the server's MLS credential;
  **decoupled from the dial address and the TLS pin** (see grounding below). For
  federation it is a domain the operator controls, globally unique **by convention**
  (OQ-D1).
- Address servers by **DNS name, not bare IP**, so a server can move box/relay with
  only a DNS change — no re-key, no re-join (the invite carries the current address;
  identity is location-independent).
- **Discovery: none.** Users join by pasting a server's invite; servers federate by
  exchanging FederationLink tokens. Mutual + manual, matching invite-only ethos.

### Grounded: three decoupled things (`runtime/config.rs`, `InvitePayload`)

```
  server_id        logical label in user@server_id (cfg example "chat") — FIXED forever
  relay_address    host:port clients dial (config public_address) — CAN change
  tls_spki_sha256  the TLS key clients + peers PIN — the security anchor
```

Identity-on-connect = the box holding the **pinned key**, found via `relay_address`,
labelled `server_id`. The pin — not the name, not the address — secures a connection,
which is what makes both questions below easy.

### OQ-D1 — RESOLVED 2026-12-07: anchor to DNS ownership by convention

`server_id` is validated only as an id-part today (`check_user_id_part`) — nothing
forces a domain. Federation needs global uniqueness, and there is **no registry (and
should be none** — invite-only, no discovery). Because `server_id` is decoupled from
the address and the pin, a name clash is a **naming ambiguity, not a security hole**:
E2EE + pinning hold regardless; a peer can only be the box whose key you pinned.

- Federating servers **SHOULD use a `server_id` that is a domain the operator
  controls** (convention; the config comment already says so). No central registry, no
  DNS-control verification at the handshake.
- A clash (two different-pinned servers sharing a `server_id`) **surfaces at
  FederationLink time** and is refused — the operator picks another name.
- Verified DNS control (TXT / well-known at the handshake) is **reserved as future
  hardening** — the pin already stops impersonation of a specific server.

### OQ-D2 — RESOLVED 2026-12-07: DNS-addressed relay, pin-secured

A move changes **only `relay_address`**; `server_id` + TLS key + DB + key_dir stay, so
no re-key and no re-join. The only gap is that existing devices hold the old address.

```
  PRIMARY   relay_address is a DNS name (not a bare IP). Move = update A/AAAA;
            clients re-resolve on reconnect. The PIN secures it — a DNS hijack
            serves the wrong key and fails the pin. (public_address already
            validates as host:port, so DNS fits with no schema change.)
  OPTIONAL  a signed "new relay is X" control message pre-cutover, so online
            devices switch without waiting for DNS TTL. Convenience, not required.
  FALLBACK  re-invite — only if BOTH address AND key change (that is a new identity).
```

Distinct from a move: a **TLS-key change** breaks every pinned client + peer → a heavy
re-pin event that belongs with the existing `admin-recovery` key-change-ack path, not
here.

---

## 7. Limits — architectural, not infrastructural (DECIDED lens)

Owner (2026-12-06): discuss limits as **code/protocol constants and architecture**,
not hardware; park the storage upgrade. Design targets for the owner's **host**:
**250 users, 2000 online devices.**

The architectural walls (independent of disk):

```
  registered users      ~tens of thousands         (just rows) — not the wall
  online devices         target 2000               (one persistent stream each)
  the all-members lobby  the real ceiling           (O(N) fan-out + handshake size)
```

- **All-members lobby fan-out is O(N):** one lobby message = N queue writes, ordered
  by a single writer. The architectural fix is *not to force everyone into one giant
  lobby* — multi-server + named groups split the fan-out. (Multi-server helps here.)
- **Handshake-size ceiling:** adding/removing a member sends a Welcome/commit that
  can carry O(N) group state; past a few thousand leaves it approaches
  `MAX_HANDSHAKE_ENVELOPE_BYTES` (256 KiB), under `MAX_REQUEST_MESSAGE_BYTES`
  (1 MiB). **Both are `protocol/` constants and are raisable in lockstep** if a
  bigger group is wanted. (Owner: raise as needed.)

→ To actually pin the hard max lobby size, trace the OpenMLS Welcome/GroupInfo path
and measure bytes-per-leaf (**OQ-L1**, code task, not done yet).

---

## 8. Across many servers & the relay (DECIDED-ish)

- Each server has **its own relay** (own static IP + DNS A-record) — the owner's
  stated expectation ("a separate server means a separate relay"). Or direct IPv6
  where the box is reachable. Routing stays **port-based + TLS-pinned**; no SNI
  (SNI would expose per-server hostnames to the relay and dent the "relay sees only
  opaque ciphertext" property).
- Federation reuses each side's existing relay (servers dial the peer relay's public
  port) — no extra relay, no new inbound port.
- A single server does **not** span boxes (its SQLite is single-writer, its keys are
  one set). "Across boxes" = different servers on different boxes, federated.

---

## 9. Onboarding / bootstrap per server

```mermaid
flowchart TD
  op["operator (host access)"] -->|provision a server| cfg["config.toml<br/>unique server_id, admin, data dir, relay"]
  cfg --> unit["systemd: vyajena@&lt;name&gt;.service"]
  cfg --> relay["its own relay (IP + DNS) OR direct IPv6"]
  unit -->|first start, no active admin| boot["mint ONE bootstrap invite → owner-only file"]
  boot --> admin["server owner-admin registers"]
  admin --> lobby["creates lobby, invites members, promotes co-admins"]
  admin -. optional .-> fed["exchanges FederationLink tokens with a peer admin"]
```

- Per-server bootstrap is per-DB (gates on "no active admin").
- The review server's **reusable admin invite** (`[review]`) stays confined to review
  (the private hardening check fails if a real server sets it); normal servers use single-use
  bootstrap. Provisioning must never set `[review]`.
### OQ-E — RESOLVED 2026-12-07: host-only, deploy-side script

Yes. Every state-changing admin op is already a host-only CLI subcommand on
`--config` with the explicit rule *"host access is the authority"* (`admin-reset`,
`review-invite`, `backup`, `egress-proxy`); bootstrap fires from the local DB + config;
the review server is already a second instance via its own config + unit + tunnel.
Provisioning follows the same model: a **deploy-side script run by someone with
host/root** on the box (+ control of its relay). There is **no network/API path to
create a server**, by design (invite-only ethos, minimal remote attack surface).

What it does:

```
  1. data dir + key dir, own system user + systemd sandbox   (§3 isolation)
  2. write config.toml: unique server_id, admin_username, loopback listen_address,
     public_address (relay DNS name), [limits], push path — NEVER [review] (private hardening check)
  3. install a systemd unit (see the one change below)
  4. point/stand up a relay (own IP+DNS, or a new port + tunnel-token on a shared relay)
  5. first start → bootstrap mints the owner-admin invite to an owner-only file
```

- **The one concrete enabler:** today there are *two hand-written units*
  (`vyajena.service` + `vyajena-review.service`) with fixed config paths. Provisioning
  wants the **`vyajena@<name>.service` template** (`%i` → `/etc/vyajena/<name>/
  config.toml`) already floated in §3. **No server-code change otherwise.**
- **Where it lives:** a `deploy/server/` script (extend `deploy.sh` or a
  `provision.sh <name>`), **not** a new server-binary subcommand — the binary's
  subcommands act on an existing DB/config; standing up the box/unit/relay is deploy
  orchestration, and bootstrap already auto-handles the admin invite.
- **"Host-only" spans two hosts:** the server box *and* the relay box
  (`deploy/relay/` tooling) — standing up the relay side is equally host-authoritative.

---

## 10. Migration path from today's single server

```
  Phase 0 (now):  real server + review server = 2 instances, by hand
  Phase 1:        generalise review-server deploy into vyajena@<name> template
                  (config + data dir + key dir + relay). No server code change.
                  The existing server is just "server 0"; nothing about it changes.
  Phase 2:        co-admins (two-tier + Model A) — group-context set widening.
  Phase 3:        federation (F1 + FederationLink + server↔server service).
  Phase 4 (later): richer trust (cross-server Q&A verify), per-group admins, etc.
```

No data migration for the existing server: it keeps `server_id`, DB, keys, pin, and
every device stays joined. Everything is additive.

---

## 11. Open questions still for the owner

| # | Question | Area |
| --- | --- | --- |
| **OQ-L1** | measure bytes-per-leaf to pin the hard max lobby size (code task) | §7 |

---

## 12. Operator worry-list — standing up a separate server + relay (#3)

A self-host / federation operator checklist (generic; "host" = the owner's box only).

- **PUSH credentials — the sharp edge (→ §13, OQ-F8):** push (APNs/FCM) is bound to
  the APP BUILD (the publisher), not the server; a non-publisher operator holds its
  users' tokens but cannot use them. RESOLVED — see §13 (publisher-hosted
  content-free wake endpoint, tiered authorization).
- **`server_id`, once and forever:** baked into certs + the server's MLS key at first
  start; changing it = re-key + re-join everyone; must be **globally unique** for
  federation; use a domain you control. Two operators picking the same name only find
  out when a federation pin clashes.
- **The relay is a second box with secrets:** its own VM + static IP + DNS A-record
  (≈ $11/mo Mumbai-class) or direct IPv6; holds the Noise key + tunnel token (0600,
  never in the repo); firewall = 443 + tunnel port only, SSH keys/IAP, logs off;
  address by DNS so the relay can move with just an A-record change.
- **Keys + DB = the server's whole identity:** back up the SQLite DB + `key_dir`;
  losing `key_dir` = identity gone = everyone re-joins / re-pins. Blobs are ciphertext,
  resendable, not backed up. Dir 0700, own system user, systemd sandbox.
- **The server TLS key pins everything:** clients pin it (from the invite) **and**
  federation peers pin it; rotating it breaks both. Guard it.
- **Bootstrap + lockout:** first start mints ONE owner-admin bootstrap invite
  (owner-only); a lost sole-admin device needs host break-glass (`admin-reset`); link a
  **2nd server-admin early** for in-band recovery; never set `[review]` on a real
  server (the private hardening check enforces).
- **Egress + hardening (mostly done by `deploy/`):** loopback-only server; push leaves
  via the egress proxy to FCM/Google/APNs only; nftables, own user, unattended
  updates, the private hardening check; watch the bill + outbound data.
- **Federation-specific:** peers dial YOUR relay (same relay, no extra port); no
  discovery (hand-exchange FederationLink tokens per peer); each link is a trust
  decision; a malicious peer can lie only about ITS OWN users.
- **Capacity (architectural):** design to 250 users / 2000 devices; don't force one
  giant lobby; raise the 256 KiB / 1 MiB `protocol/` ceilings if a group needs it.

> Do-once-right: `server_id`, the server TLS key. Don't-lose: `key_dir` + DB.

## 13. Push across operators (OQ-F8) — RESOLVED 2026-12-07

**The grounding fact (owner): push creds belong to a published app, not a server.**
APNs/FCM credentials are bound to an app build (Apple Team + bundle id; Firebase
project), so only the server holding the creds for the app a user *installed* can wake
that user. Two worlds follow, and **both are supported** (see §14 — protocol vs
artifacts):

- **Default — the owner's app is the one publisher.** Most servers run devices on the
  owner's App Store / Play build; those can only be woken with the owner's creds, held
  only on the owner's server. A non-publisher server holds its users' *tokens* but
  cannot send → it calls the owner's wake endpoint (below).
- **Self-publisher — an operator ships their own app** (own Team / Firebase / bundle
  id), holds their own creds, and wakes their own users *directly*. No dependency on
  anyone; strongest isolation. The tiers below do not apply to them.

**Cross-app federation:** push always follows the **user's app**, never the
conversation's host — each side is woken by its own app's publisher-server. iOS has no
self-host push escape (Android has UnifiedPush), which is *why* the tiers exist: for
operators who will not become Apple/Google publishers themselves.

**Mechanism — creds never leave the publisher's box, in any tier:**

```
  peer server has B's device TOKEN     (B registered there)
  publisher server has the CREDS       (sole publisher)
        │
  peer → publisher gRPC push endpoint  (content-free wake + token_B)
        │
  publisher server does the APNs/FCM send with its own creds
```

"Use my push" = *call my endpoint*, never *hold my key*. Copying creds to a trusted
peer is **rejected** — it re-opens the whole-app blast radius this section exists to
avoid.

**The tiers are authorization policy on that one endpoint:**

```
  TIER 1  every handshake peer (lives = the handshake's lifetime)
          accept a wake ONLY for a conversation involving MY users
          → A@me ↔ B@peer chatting → I wake both
          → B@peer ↔ C@peer (peer-internal) → REJECTED (no push)
  TIER 2  trusted peer (I've seen their security — inner circle)
          accept ANY wake from them, incl. their peer-internal B↔C traffic
          = I am their push provider
  TIER 3  = TIER 2, paid
          minted 30-day token; renew-on-subscription; revocable anytime
```

So a free (tier-1) operator's users get push **only** on cross-server chats that
touch the publisher; push for their *own* internal traffic is exactly what tier 2
(trust) / tier 3 (pay) sells.

**Guard rails:** content-free payload (token + kind/convo-ref, never body/sender/
count); tier-1 scope-check (caller shares the convo); per-peer / per-token
rate-limit; **immediate** revocation (not just 30-day expiry); per-token scope on
tier 3.

**Consequences accepted (owner):**

- **Sole publisher-of-record.** Every user installed the publisher's app → all App
  Store / Play liability across the whole federation is the publisher's.
- **The publisher push endpoint is a SPOF** for all non-local push (and all tier-2/3
  internal push). Down = no cross-server notifications anywhere.
- **The publisher sees wake metadata** (which device, when) for everyone woken;
  content stays E2EE (never readable).

**Implementation note:** `server/src/push` already abstracts a `PushProvider` trait
(`Providers::load`, `--push`) and builds the content-free payload in one place, so
this is a `ForwardToPublisher` impl + the gRPC endpoint + an authorization policy —
not a redesign.

**Rejected:** sharing `.p8` / FCM service-account keys across operators (Team/
project-wide blast radius; publisher liability handed to every operator; fleet-wide
rotation on any leak).

**OQ-F8e — RESOLVED 2026-12-07:** tier 3 (paid) is a **later commercial layer**, not
in the first federation cut. T1 (and T2 for trusted peers) come first; paid push is
deferred.

## 14. Protocol vs infrastructure vs artifacts (the interop layering)

Owner requirement (2026-12-07): support operators who **truly self-host** — their own
server, their own relay, **and their own published app** — and still let everyone
federate. That forces a clean three-layer split, so the *only* thing two parties must
share to interoperate is the **protocol**.

```
  PROTOCOL        the interop contract — the ONLY thing that must match to federate
                  proto/vyajena/v1 wire; MLS group semantics + commit authority;
                  the group-context extensions 0xF0A1/A2/A3; identity user@server_id
                  + TOFU pinning; the FederationLink handshake; the protocol/ constants
                  (ceilings, timings, signing labels).
                  Contains NO bundle id, Team, Firebase project, relay addr, or brand.

  INFRASTRUCTURE  per-deployment, swappable (already location-independent)
                  server_id (a domain you own), relay (IP/DNS/port), TLS pin, box,
                  DB, key_dir.

  ARTIFACTS       per-publisher — the published app + its push identity + branding
                  the compiled iOS/Android build, bundle/application id, Apple Team
                  .p8, Firebase project, store listing, name/icon.
                  This is what push creds bind to (§13).
```

Consequences:

- **The core is white-label.** The same client/server/protocol source compiles into any
  operator's artifact via build-time config (bundle id, push identity, branding) — a
  self-hoster publishes under their own developer account **without forking the
  protocol**.
- **Identity & trust already live in the protocol layer, not the artifact.** A user's
  MLS credential / pinned identity key is independent of which build they run, so
  cross-app federation needs no new trust model (still TOFU, still `qa-verification`).
- **Push follows the artifact** (§13): each user is woken by the publisher-server of
  the app they installed; self-publishers wake their own, non-publishers borrow a
  tiered wake endpoint.
- **Protocol version + the `protocol/` ceilings become the compatibility surface.** Two
  different apps in one MLS group must agree on protocol version and on the
  handshake/message ceilings — if app X raised `MAX_HANDSHAKE_ENVELOPE_BYTES` and app Y
  did not, a large Welcome breaks on Y.

### Interop mechanism already in the contract (grounds G1/G2)

The client↔server layer already solves version + limits; federation **reuses** it:

```
  VERSION  Hello.protocol_version + ServerInfo.supported_protocol_versions
           negotiate_protocol_version() = highest common; monotonic feature ladder
           (v2 DMs, v3 named groups, v4 presence); per-feature gates
           server_knows_dms/_named_groups/_presence; no overlap → FAILED_PRECONDITION
  LIMITS   ServerInfo.Limits advertised; client refuses to send over it, server
           rejects TOO_LARGE. handshake(256KiB)+app(64KiB) = FIXED protocol/ consts;
           max_video_blob_bytes = config-driven, clamped to a protocol-defined max.
  (PROTOCOL_VERSION=4, SUPPORTED=[1,2,3,4] in protocol/src/wire_transport.rs)
```

### Resolved (2026-12-07)

- **OQ-G1 — version across the federation link: reuse the existing mechanism.** The
  FederationLink exchanges each server's `supported_protocol_versions` and negotiates
  the **highest common** version per link (same `negotiate_protocol_version`, same
  empty-overlap refusal that echoes the versions); the per-feature capability gates
  give graceful degradation (a v3↔v4 link just has no presence), and group features
  follow the host's version (F1, one authority). Because protocol version lives in the
  shared `protocol/` crate, **"cross-app" compatibility reduces to "cross-version"
  compatibility** — two differently-branded apps at the same version are compatible by
  construction. No new scheme.

- **OQ-G2 — ceilings are a FIXED interop floor (owner).** The handshake-envelope
  (256 KiB) and application-ciphertext (64 KiB) limits stay **fixed `protocol/`
  constants** compiled into every build; changing one is a protocol-version bump
  everyone adopts, never a per-operator knob. **Same `protocol/` = compatible, full
  stop** — a self-publisher cannot unilaterally raise a ceiling and break shared
  groups. The server still advertises them in `ServerInfo.Limits`, and the min-across-
  participating-servers clamp holds trivially because the value is identical
  everywhere. The config-driven+clamped `max_video_blob_bytes` pattern is reserved
  **only** for limits that genuinely need per-operator tuning; the transport ceilings
  are not among them.

### OQ-G3 — the artifact seam (RESOLVED 2026-12-07, explore level)

Most of the seam already exists. The three buckets, grounded in the tree:

```
  PROTOCOL (fixed — must match to federate)        off-limits to white-label
    protocol/ consts (PROTOCOL_VERSION, ceilings, signing labels, cert checks),
    proto/ wire, group-ctx ext ids 0xF0A1/A2/A3, identity format, MLS ciphersuite
  INFRASTRUCTURE (runtime, per-deploy)             already NOT in the app ✅
    server_id + relay addr → carried by the INVITE (InvitePreview.relayAddress,
    user@server_id); no hardcoded server/relay default in app/lib
  ARTIFACT (build-time, per-publisher)             the actual seam
    bundle id · Apple Team/.p8 · FCM project · app name · icon/branding ·
    safety contact · store listing
```

Already externalized (out of the repo):

- Android push: `google-services.json` from `~/.vyajena-push/` via Gradle prop
  `vyajena.googleServices`; a release fails without it unless `-Pvyajena.allowNoPush`
  (push D8); FCM only.
- iOS push: APNs via `UNUserNotificationCenter`, **no Firebase**; `AuthKey_*.p8`
  gitignored.
- Server push: `credentials_dir` holds `fcm-service-account.json` + `AuthKey_<id>.p8`;
  config carries `apns_team_id` + `apns_topic` (push D6).

Still hardwired → the remaining white-label work:

```
  com.purplechaamba.vyajena  android build.gradle.kts (namespace+applicationId);
                             iOS pbxproj (Runner + NotificationService ext + tests)
  "vyajena" / display name   pubspec, CFBundleDisplayName
  icon + branding assets     assets/
  support@purplechaamba.com  moderation.dart (publisher safety contact)
  store/ listing metadata    per-publisher
```

**Seam = lift bundle id + branding into a build-time "artifact profile"** (a
`vyajena.appId` Gradle prop + an xcconfig bundle-id var incl. the NotificationService
suffix + a generated Dart branding / `--dart-define` + an assets dir), mirroring how
push creds already work. The concrete parameterization is a future implementation
change, not an explore decision.

**Binding rule (artifact ↔ infra):** a self-publisher's server `apns_topic` **must
equal** its app's bundle id, and its `apns_team_id` + creds must belong to that app's
Apple Team / Firebase project. Mismatch = push silently fails → worth a startup check.

**Fixed-for-compat invariant:** a white-label build may change **only the ARTIFACT
bucket**. It compiles the unmodified `protocol/` + `proto/` contract (version
negotiated per G1) and must not alter the ceilings (G2), the group-context extension
ids, signing labels, cert-check rules, or ciphersuite. **Change the artifact, never
the protocol.**

## 15. Decisions log (owner, this session)

```
  2026-12-05  explore started; review server = proof of process-per-server
  2026-12-06  isolation = process per server (crash + compromise isolated)
  2026-12-06  terminology: "server" generic, "host" = owner's box only
  2026-12-06  co-admins = YES; two tiers (server-admin, group-admin); Model A
  2026-12-06  groups are member-private even from other admins
  2026-12-06  federation IN scope: F1 home-server; admin-to-admin handshake
  2026-12-06  cross-DM → initiator hosts; shared group → creator's server hosts
  2026-12-06  federation link = bidi, one connection; linker dials
  2026-12-06  host-offline stall accepted; remote push from the user's own server
  2026-12-06  limits discussed as architecture/code; host target 250 users / 2000 devices;
              256 KiB handshake + 1 MiB req ceilings are raisable protocol/ constants
  2026-12-06  captured the operator worry-list (§12); push-across-operators (OQ-F8)
              analysed + PARKED to revisit 2026-12-07
  2026-12-07  OQ-F8 RESOLVED: one publisher/one app/one cred-set; non-publisher
              servers call the publisher's content-free gRPC wake endpoint (creds
              never leave the publisher). Tiers: T1 wake-my-users (every peer),
              T2 publisher-of-record for a trusted peer's users, T3 = T2 paid
              (revocable 30-day token). Shared-.p8-across-operators rejected.
              Accepted: sole publisher liability, endpoint SPOF, wake metadata.
              Left open OQ-F8e (paid tier in first cut?).
  2026-12-07  OQ-F8e RESOLVED: paid tier 3 = later commercial layer, not first cut.
  2026-12-07  REQUIREMENT: support true self-hosters with their OWN published app;
              separate PROTOCOL (interop contract) from INFRASTRUCTURE (per-deploy)
              from ARTIFACTS (per-publisher app + push identity); core is white-label;
              push follows the app's publisher; opened OQ-G1/G2/G3 (§14).
  2026-12-07  OQ-G1 RESOLVED: federation reuses the existing version mechanism
              (Hello/ServerInfo + negotiate highest common per link; per-feature gates;
              cross-app = cross-version since version lives in protocol/).
  2026-12-07  OQ-G2 RESOLVED: transport ceilings (256 KiB handshake, 64 KiB app) stay
              FIXED protocol/ constants — same protocol/ = compatible; no per-operator
              raise. Config-driven+clamped limits (video pattern) only where tuning is
              genuinely needed.
  2026-12-07  OQ-G3 RESOLVED (explore level): 3 buckets — protocol (fixed) /
              infra (invite-carried, already out of app) / artifact (build-time).
              Push creds already externalized (~/.vyajena-push, D6/D8); remaining
              white-label work = lift bundle id + branding into a build-time artifact
              profile. Binding: server apns_topic == app bundle id. Invariant: change
              the artifact, never the protocol. Concrete parameterization = future impl.
  2026-12-07  OQ-C3 RESOLVED: no roster sync. server-admin ≠ group-admin; server-admin
              status is NEVER written to per-group 0xF0A1 (grounded in
              check_commit_authority + the always-allowed server external-sender Remove).
              Group-admin change = one commit in that group; server-admin promote = one
              server-state change, zero group commits; server user-removal rides the
              external sender. No fan-out; member-privacy preserved.
  2026-12-07  OQ-D1/D2 RESOLVED: server_id, relay_address and tls_spki_sha256 are
              decoupled (the PIN is the security anchor). D1 = server_id anchored to
              DNS ownership by CONVENTION (no registry, no verification; clash refused
              at FederationLink); D2 = DNS-addressed relay as primary (move = A/AAAA
              update, pin secures it), optional signed pre-cutover notice, re-invite
              only if the key also changes. TLS-key change = separate admin-recovery
              re-pin event.
  2026-12-07  OQ-E RESOLVED: provisioning a server = host-only deploy-side script (no
              network/API path), mirroring admin-reset/review-invite/bootstrap "host
              access is the authority". One enabler = the vyajena@<name>.service unit
              template; no server-code change. Host-only spans server box + relay box.
  2026-12-07  scoped multi-server-on-one-box to SCENARIO 1 (one trusted host, one admin
              per server instance). One box = one host trust domain: root sees each
              server's keys+metadata (can impersonate/DoS) but NEVER E2EE content.
              Mutual distrust → separate boxes + federation, not co-location.
  2026-12-06  captured the whole exploration as 5 OpenSpec changes (multi-server-
              instances, server-federation, co-admins, push-across-operators,
              white-label-artifact); all validate --strict. No implementation.
  2026-12-06  spec-finalization answers (owner, "Accept all"):
              · multi-server-instances: live real server STAYS on /etc/vyajena/config.toml
                + vyajena.service; vyajena@real alias DEFERRED.
              · co-admins: owner-admin seat is PERMANENT (no demote; recovery via
                admin-recovery/replace-user). Co-admins are additive.
              · push: paid Tier 3 = later layer (ship T1+T2 first); co-located two-
                instance host test uses the host's single push cred-set directly (no wake
                endpoint needed until a separate operator is involved).
              · white-label: artifact/bundle-id binding check WARNS (does not refuse) on
                mismatch, so dev/local builds run.
              · federation: forwarded frames WRAP the existing Envelope (D8); a forwarder
                sees only its own users' server-side participation, never the home roster
                (D9, member-privacy).
              · build order: multi-server-instances → server-federation; federation runs
                as its own dedicated build session.
```

## 16. Out of scope (still)

- Now captured as 5 OpenSpec changes (all validate `--strict`); no implementation yet.
- Did not touch running servers, `server/local.toml`, or the host.
- Cross-server **discovery** (a directory) — federation here is manual/mutual only.
- Distributed co-ordination of one group across servers (F2) — rejected.
