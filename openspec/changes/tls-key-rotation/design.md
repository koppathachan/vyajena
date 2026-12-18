## Context

How the server is authenticated today:

- On first start the server makes one TLS key (ECDSA P-256) in its key folder
  and rebuilds a self-signed certificate from it at every start
  (`server/src/runtime/server_keys.rs`, `tls.rs`).
- An invite carries the SHA-256 of that key's SubjectPublicKeyInfo
  (`InvitePayload.tls_spki_sha256`). The core stores it in its `account` row
  and its certificate verifier accepts exactly that key and nothing else
  (`client/src/net/tls.rs`). No certificate authority, name or date is checked.
- Device authentication signs a TLS exporter value of the connection, so it is
  bound to whichever key the connection used; it needs no change.

There is no way to move clients to a new key. `deploy.sh --reset` makes one by
deleting the database and keys, which loses every user, device, group and
queued message. The owner's requirement: change the key with no loss of data or
history and no action from users.

Constraints: no certificate authority and no domain name (wire-transport); the
relay stays a dumb TCP forwarder; Dart never sees keys; rules shared by server
and core live in `protocol/`.

## Goals / Non-Goals

**Goals:**

- Replace the server's TLS key and lose nothing: users, devices, groups,
  queued messages, blobs and each device's local history stay.
- No user action, including for devices that were offline during the rotation.
- A stolen copy of the old key cannot be used to steer clients to an attacker's
  key, or to pull updated clients back to the old one.
- The owner cannot strand an active device by accident.

**Non-Goals:**

- Rotating the MLS external sender key, device keys or user identity keys.
- Rotating the relay's Noise key or the tunnel token (they already rotate
  through the relay's scripts).
- Scheduled or automatic rotation.
- Rescuing a device that never ran a rotation-aware app version before a
  rotation: it re-joins through the existing re-invite flow.

## Decisions

### D1. A rotation authority vouches for the new key

A new TLS key is accepted only on the word of a **rotation authority**: an
Ed25519 key that never sits on the server host.

Alternatives considered:

| Who vouches | Why not |
|---|---|
| The old TLS key signs the new one | The reason to rotate is usually that the old key may have leaked; whoever holds it could then vouch for their own key. |
| The server announces the next pin over the current connection | Same weakness, and it needs a window in which every device must connect; a device offline through the window is stranded. |
| The admin's identity key | It lives on a phone, can itself be re-keyed (admin recovery, re-invite), and would need a signing flow in the app. A separate key keeps the server's identity independent of any user's. |
| A certificate authority or domain | Against the transport's rule: no CA, no name. |

### D2. The authority's private key stays with the owner

`secrets.sh` creates it once in the settings folder outside the repository
(`~/.vyajena-relay/tls-rotation.key`, mode 0600), beside the secrets that
folder already holds. Only its public half goes to the server's key folder.
Someone who steals the host gets the TLS key but cannot make a statement.

That folder already holds the SSH key to the host and the tunnel token, so it
is already as sensitive as the host; this adds no new place to guard.

Decided (owner, 2026-12-05): the authority is this off-host key, and it must
have a copy off the machine that does not depend on one computer or one
operating system. Unlike the folder's other secrets, which can be made again,
a lost authority key cannot be replaced: no further rotation is possible
without it (see Risks). The key is 32 bytes, so its backup is one line of text
that fits any password manager:

```
vyajena-rotation-key-v1:<43 characters>
```

- `secrets.sh rotation-key show` prints that line, to a terminal only (it
  refuses a pipe or a file), for the owner to copy into their password manager
  as a secure note.
- `secrets.sh rotation-key verify` asks the owner to paste the stored line
  back, without echo, and compares it with the key on disk. On a match it
  records the key's public hash in `tls-rotation.key.verified`.
- `secrets.sh rotation-key restore` takes the pasted line the same way and
  writes the key file with mode 0600, on a new machine.
- **No unproven key goes into service**: `deploy.sh` installs the authority's
  public half on the server, and invites start carrying it, only when the
  verified marker matches the key. Until then deploy works as before and says
  what is missing.
- The line is never an argument, an environment variable or a log entry, and
  the owner runs these three commands themselves: nobody else sees the key.

Alternatives considered:

| Where | Why not |
|---|---|
| An encrypted archive of the whole settings folder in a synced cloud folder | A second passphrase to remember, which would end up in the password manager anyway; everything else in the folder can be made again. |
| The password manager's command-line tool, driven by the scripts | Ties the repository to one product and puts a logged-in vault session in reach of the deploy scripts. |
| Paper only | Fine as a second copy; alone it is lost with the house the server is in. |

### D3. Statements

A statement says: for server `server_id`, at sequence `seq`, the TLS key is the
one with SubjectPublicKeyInfo hash `spki_sha256`, and the authority from now on
is `next_authority` (normally the same key).

- Signed with Ed25519 over a label defined in `protocol/` followed by the
  fields in a fixed-length encoding. The server id is in the signed bytes, so a
  statement for the review server is useless against the real one.
- `seq` starts at 1 and goes up by one per rotation.
- Fixed size, about 140 bytes. Encoding, label and limits live in
  `protocol::wire_transport`, used by server and core alike.

### D4. Statements travel in the certificate

The server's certificate is self-signed and rebuilt at each start, so it can
carry two non-critical extensions under a private object identifier:

- the authority's public key, and
- the statements a client may need: the latest one, and every earlier one that
  changed the authority (a short chain; normally just the latest).

The client's verifier sees the certificate before anything else is sent, so it
can decide in the handshake itself.

```mermaid
sequenceDiagram
  participant C as Core (pins key K1, holds authority A, seq 0)
  participant S as Server (now key K2)
  C->>S: TLS ClientHello
  S->>C: Certificate for K2 + statement {seq 1, hash(K2)} signed by A
  Note over C: hash(K2) is not the pin<br/>statement verifies with A, seq 1 > 0<br/>accept K2 for this handshake
  S->>C: CertificateVerify (proves it holds K2)
  Note over C: handshake complete:<br/>store pin = hash(K2), seq = 1
  C->>S: Devices.Authenticate (as before)
```

Alternative: a `GetRotation` RPC. Rejected: it has to run over a connection
the client already trusts, which means serving the old key for a while (the
key being retired) and stranding devices that miss the window.

Consequences: no overlap period, the old private key is deleted at once, and a
device that was offline for months, through several rotations, catches up on
its next connection.

### D5. The client's rule

```mermaid
flowchart TD
  A[certificate received] --> B{key hash == pin?}
  B -- yes --> OK[accept]
  B -- no --> C{holds an authority?}
  C -- no --> X[server identity error]
  C -- yes --> D{statements verify in order from the held authority,<br/>each seq > stored seq,<br/>last one names this server and this key?}
  D -- no --> X
  D -- yes --> T[accept for this handshake]
  J[invite or link approval<br/>carries an authority] --> K[store it with the pin,<br/>before the first connection]
  T --> H{handshake completes?}
  H -- no --> X
  H -- yes --> P[store pin, seq and authority]
  OK --> L{holds no authority and<br/>certificate carries one?}
  L -- yes --> S[store it]
```

- The pin, sequence and authority are stored only after the handshake
  completes, that is after the server proved it holds the key.
- Sequence numbers only go up, so an old key with its old statement is refused
  by any client that has moved on.
- A new device takes the authority from its invite, beside the pin:
  `InvitePayload.tls_rotation_authority`, the 32-byte public key. The server
  fills it in for invites; for a device-link approval, which is the same
  message without a code, the approving device fills in the one it holds. So
  everything a device trusts about the server comes from one place, and a new
  device is ready for a rotation before it has connected once.
- A device that holds none (it joined before this change, or its invite was
  made before the server had an authority) learns it on a connection to the
  pinned key, once (trust on continuity).
- A held authority is never replaced by what a certificate shows, only by a
  statement from the held one.

Decided (owner, 2026-12-05): the authority goes into invites. It was first
proposed to leave it out to keep the change small. Without it, a device
joining while the TLS key is already in someone else's hands could be given
that person's authority on its first connection, and a later rotation would
not rescue it.
- Storage: one migration adds the authority key and the sequence beside
  `tls_pin` in the core's `account` row. Nothing reaches Dart.

### D6. The readiness gate

An app version from before this change cannot follow a rotation, and an
updated app that has not connected since updating has no authority yet. Either
would be locked out. So:

- `AuthenticateRequest` gains `tls_rotation_authority_sha256`: the hash of the
  authority the client holds, empty if none. Old clients do not send it.
- The server records it per device.
- `rotate-tls status` lists every non-revoked device with its user and one of
  three states: **ready** (reported the server's authority), **not ready**
  (connected within the inactivity period of 7 days, group-membership:
  Inactive devices are kept out, without reporting it: an old app version, or
  an updated app not opened since) or **inactive**. It exits non-zero while
  any device is not ready, and the rotation command stops then. This is how
  the owner sees who still has to update; the server does not learn app
  version numbers, only whether a device can follow a rotation.
- Devices inactive for longer do not block: they are already out of their
  groups and come back through the existing flows.
- Emergency override: `deploy.sh --rotate-tls --strand <user>[,<user>...]`.
  It takes users, not device ids, and any number of them: naming a user
  accepts stranding that user's not-ready devices (their ready devices carry
  on). It goes ahead only when every not-ready device belongs to a named
  user, so a device that became active since the owner last looked still
  stops it. It prints each stranded device with its user; those devices stop
  connecting and re-join by re-invite. There is no "strand all" form.

Decided (owner, 2026-12-05): the override stays, and it takes several users.

### D7. Rotation on the host

```mermaid
sequenceDiagram
  participant M as Owner's Mac (authority key)
  participant H as Host
  M->>H: backup.sh
  M->>H: rotate-tls status
  H-->>M: every active device is ready
  M->>H: rotate-tls prepare
  H-->>M: hash of the next key, next seq (private key stays on the host)
  Note over M: sign the statement with the authority key
  M->>H: rotate-tls commit (statement)
  Note over H: verify, then swap key and statement atomically,<br/>delete the old private key
  M->>H: restart vyajena.service
  M->>H: check: the relay presents the new key
```

- `prepare` and `commit` are host-only subcommands, like `admin-reset`; there
  is no network path to them.
- `commit` verifies the statement before touching anything; a failure leaves
  the current key in service.
- The swap is a rename within the key folder followed by a directory sync. The
  database is not opened for writing.
- The server restarts once; devices reconnect by themselves as after any
  deploy.
- The review server has its own key folder and server id and rotates the same
  way, separately. So does every instance from `server-instances`: each has its
  own key folder, server id and rotation authority.

### D8. Rollout: update first, rotate later

Decided (owner, 2026-12-05): the update goes out first, and the key is rotated
only once every phone is on it.

1. Ship server and app with rotation. From then on the server's certificate
   carries the authority and devices learn it as they connect. Nothing else
   changes; the pin is the same.
2. The owner watches `rotate-tls status` and asks the users it lists as not
   ready to update and open the app.
3. When every active device is ready, rotate.

The first step must reach devices before the key is at risk: a device learns
the authority over a connection secured by the current key (D5).

### D9. Federation peers follow the same statement

Decided (owner, 2026-12-17): a federated peer server follows a rotation the way
a device does. Its FederationLink carries this server's rotation authority, it
verifies the statement in the certificate with the same `protocol/` rule, and it
stores the new pin and sequence for the link in its database. Each side reports
in `LinkHello` the authority it holds for the other, so the readiness gate can
count links as it counts devices. Rejected: peer operators editing their pin by
hand (the link stays down until they do), and refusing rotation while any link
exists. The requirement ("A link follows the peer's TLS key rotation") and its
tasks (section 7) moved here from `server-federation` on 2026-12-17 (owner):
federation is parked, but its link code is on main, and keeping the requirement
there tied that change's archive to this one. It is built in this change: the
dial side and the accept side both run
`protocol::wire_transport::decide_pin`, keep the followed pin and sequence per
link in `federation_link_tls`, and the gate lists a link whose peer has not
reported this server's authority.

### D10. Refinements made while building

- **Object identifiers.** The two extensions sit under
  `2.25.6476793810953905079.1` (authority) and `.2` (chain). `2.25` arcs are
  meant to be a whole 128-bit UUID, but the certificate library takes arcs as
  `u64`, so the arc is a random 63-bit number instead. It is still unregistered
  and private; only our own code reads it.
- **Encoding (D3).** A statement is `version (1) | seq (u64 BE) | spki_sha256 |
  next_authority | server_id length (u8, 1..=255) | server_id | signature`, the
  signature over `vyajena2-tls-rotation-v1 || everything before it`. A chain is
  a count (1..=32) followed by each statement with a `u16` length. Each
  extension value is a DER OCTET STRING.
- **The authority file is the chain's root (D4, D7).** `tls_rotation_authority.pub`
  holds the authority the chain starts from and `commit` never rewrites it: the
  server verifies its whole chain from it at start-up and refuses to start
  (naming the rotation statement, no port open) if it does not lead to the
  current key. The certificate and invites carry the *current* authority (the
  last `next_authority`). So deploy installs the file only when it is absent and
  leaves a different one alone; an authority change travels as a statement.
- **The client's walk (D5).** Sequences in a chain must strictly increase or
  the whole chain is refused. Statements at or below the stored sequence, for
  another server id, or that do not verify with the authority reached so far
  are skipped rather than fatal, so a device that holds a newer authority than
  an earlier link of the chain still follows. A pinned connection also learns
  the sequence when the certificate's last statement names the pinned key (a
  device that joined after a rotation is then not open to a replay of an older
  statement).
- **Store after the handshake (D5).** The verifier only records its decision;
  the engine and the register/link paths persist it once the connection is up.
  The update is monotonic in the sequence.
- **Report at once (D6).** A device that has just learned an authority skips
  session resumption for that connection, so its full `Authenticate` reports
  the authority before the gate is next read.
- **`--strand` (D6).** An entry with `@` names a user; one without names a
  federation peer's server id (task 7.4). The gate counts a
  device's last activity as its last presence, or its creation if it never
  connected.
- **Interrupted commit (D7).** `commit` writes the chain (temp file and rename)
  before renaming the next key over `tls_key.pem`; a start that finds a
  `tls_key.next.pem` the chain already vouches for finishes the swap.
- **The signing key on the Mac (D2).** One line,
  `vyajena-rotation-key-v1:<base64url of the 32-byte seed>`; the server binary
  signs with it (`rotate-tls sign`) and prints its public half
  (`rotate-tls public`), so no second tool is needed.
- **Test pyramid (task 3.4).** The variants of the rule (replay, another
  signer, no authority, wrong server, sequence, chain) are fast tests in
  `protocol/tests/protocol/tls_key_rotation.rs`; `client/tests/` has one slow
  flow: an online device, a device offline across two rotations with a queued
  message, an invite-joined and a link-approved device that first reconnect
  after the rotations, and a device whose invite carried no authority.

## Risks / Trade-offs

- [The old key leaked before every existing device learned the authority] →
  someone holding it who can also intercept that device's traffic could hand
  it their own authority. Mitigation: roll out step 1 early; the gate shows
  who has not connected yet. A device that already holds the authority, and
  any device that joined with an invite carrying it, is safe.
- [The authority key is lost] → no further rotation; the current TLS key stays
  in service. Mitigation: the verified copy of D2, and D3's `next_authority`
  lets the owner move to a new authority while they still have the old one.
- [The authority key is stolen, from the owner's machine or from the password
  manager] → with the ability to intercept traffic, the thief can present
  their own key. The settings folder already holds the host's SSH key, so the
  machine adds no new exposure; the password manager is a new place, guarded
  by its own password and second factor. Replace a suspect authority with a
  statement naming a new one.
- [A stranded device after an override] → it re-joins by re-invite. Whether
  its local history survives a re-invite is not verified here; the override
  says so before it goes ahead.
- [A device on an old app version when the owner rotates] → the gate refuses.
- [Longer invites] → about 45 more characters; older invites and older apps
  ignore or lack the field and fall back to learning at first connection.
- [A bug in the verifier accepts a bad statement] → the statement rule lives in
  `protocol/` with its own tests, including replay, wrong server, wrong signer
  and sequence rollback; the verifier only calls it.
- [Certificate grows] → about 200 bytes with one statement; a chain is only as
  long as the number of authority changes.

## Migration Plan

1. Proto, `protocol/`, server, core and the federation link, with one test
   against the real server in `client/tests/` (a server restarted with a
   rotated key twice, a device offline across both) and the rule's variants,
   replay included, in `protocol/tests/`.
2. Release server and app (D8 step 1). `deploy.sh` creates the authority key
   if absent; the owner stores and verifies its backup (D2); the next deploy
   installs its public half. The pin is unchanged. Replace the review
   server's invite in the store review forms.
3. When the gate is clean and the owner chooses: `deploy.sh --rotate-tls`.

Rollback: before a rotation, deploying the previous server version is safe
(clients ignore a missing extension). After a rotation there is no way back to
the old key, by design; the backup taken first restores the old key only for a
restore of the whole server.

## Open Questions

None. Decided by the owner on 2026-12-05: the off-host authority key, its
backup in a password manager, the authority in invites, the gate override by
user, and the rollout order.
