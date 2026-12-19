## Why

A server's TLS key can never change today: clients accept only the key pinned
in their invite, and the only way to a new key is `deploy.sh --reset`, which
deletes every user, device, group and queued message and makes everyone
re-join. An owner who thinks the key may have leaked (a stolen or decommissioned
disk, a restored copy, a migration from unencrypted storage) therefore has to
choose between a possibly compromised key and wiping the deployment. Rotating
the key must be routine, lose nothing, and need no action from users.

## What Changes

- **A rotation authority**: an Ed25519 key the owner keeps off the host, in the
  settings folder outside the repository. It is the only thing that can vouch
  for a new TLS key. The host never holds its private half.
- **A proven backup of that key**: it is one line of text the owner stores in
  their password manager (or anywhere else they trust). The key does not go
  into service until the owner has pasted the stored copy back and it matched.
- **Signed rotation statements**: "server S, sequence N, TLS key hash H",
  signed by the authority. The server carries its current statement, and the
  authority's public key, inside its self-signed certificate, so a client gets
  them in the TLS handshake itself: no extra round trip, no window in which
  both keys must be served.
- **Clients follow a vouched-for key**: a client that meets a key other than
  its pin accepts it only with a valid statement from the authority it already
  holds and a sequence number higher than any it has seen, then stores the new
  pin. A device that was offline through one or many rotations catches up on
  its next connection. Without a valid statement the connection is refused as
  today.
- **Clients learn the authority once** and never replace it without the old
  authority's signature. A new device gets it from its invite or its
  device-link approval, beside the pin. A device that joined before this
  change learns it from a connection to the key it already pins.
- **Readiness gate**: each device reports which authority it holds when it
  authenticates; the server refuses to rotate while an active device has not
  learned it, and lists which ones, so a rotation never strands a device by
  accident. In an emergency the owner can rotate anyway by naming each user
  whose not-ready devices they accept to strand; those devices re-join by
  re-invite.
- **Update first, rotate later**: the app and server with rotation are
  released first. `rotate-tls status` shows every device as ready, not ready
  or inactive, so the owner can see who still has to update before rotating.
- **One command**: `deploy.sh --rotate-tls` runs the pre-change step, checks readiness, has
  the host make the new key (the private key never leaves it), signs the
  statement on the Mac, swaps the key, restarts and verifies. The users, the
  groups, the queued messages and every device's history are untouched.
- **No rollback to an old key**: sequence numbers only go up, so a stolen old
  key and its old statement cannot pull an up-to-date client back.
- **BREAKING (compatibility)**: an app version from before this change cannot
  follow a rotation. The readiness gate keeps the owner from rotating while
  such a device is active.

Open decisions resolved: none listed in `docs/architecture-decisions.md`; it
adds one (who may vouch for a new server key), decided by the owner in this
change. `.proto` files touched: `proto/vyajena/v1/devices.proto`
(`AuthenticateRequest` gains one field) and `proto/vyajena/v1/admin.proto`
(`InvitePayload` gains one field). No invariant changes: clients still
trust no certificate authority and no domain name, and still pin one key.

## Capabilities

### New Capabilities

- `server-federation`: one requirement, "A link follows the peer's TLS key
  rotation", moved here from the parked `server-federation` change (2026-12-17).
  That change adds the rest of the capability when it is unparked.

### Modified Capabilities

- `wire-transport`: the pinned-TLS requirement accepts a key vouched for by the
  rotation authority; new requirements for the statement, for learning the
  authority, and for reporting it at authentication.
- `device-identity`: "Invites" — the invite payload also carries the rotation
  authority's public key.
- `server-runtime`: "First start" no longer says the pin never changes; new
  requirements for carrying the statement and for the host-only rotation
  commands.
- `server-deployment`: new requirements for the authority key as an owner
  secret and for the scripted rotation with its readiness gate.

## Impact

- `proto/vyajena/v1/devices.proto`, `proto/vyajena/v1/admin.proto` and the
  generated `pb.rs` files. Invites grow by about 45 characters; invites made
  before this change still work.
- `protocol/`: the statement's encoding, signing label and certificate
  extension ids, shared by server and core.
- `server/`: certificate building, key folder, a `rotate-tls` subcommand, one
  column per device.
- `client/`: the pin verifier, the invite and link-approval payloads, one
  migration (authority and sequence beside the pin). No change to `bridge/src/api/` or the Dart app.
- `deploy/`: `secrets.sh` makes the authority key once and gains
  `rotation-key show | verify | restore`; `deploy.sh` installs its public half
  once the backup is verified and gains `--rotate-tls`; the private hardening check verifies it.
- The review server's invite pasted into the store review forms is replaced
  once, so reviewers' devices get the authority too.
- `docs/architecture-decisions.md`: the transport section.
- `server/src/federation/` and `federation.proto`: a link follows a peer's
  rotation (design D9, tasks section 7). Dormant until federation is unparked.
- Works with `host-data-encryption`: after migrating a host from plain
  storage, a rotation retires the key that sat on the old medium.
