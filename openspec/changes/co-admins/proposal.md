## Why

A server instance has exactly one admin today: `admin_username` in its config, and
every group context's `0xF0A1` names that one user. The server treats that user as
admin in every group (`server/src/auth/mod.rs`: `is_admin = username ==
admin_username`). If the admin's identity device is lost or logged out, nobody can
admit users to the lobby or manage a group until an operator `admin-reset`. The owner
wants **two admin tiers**, server-admin and group-admin, with co-admins. That way the
work can be shared, and losing one device does not lock the server.

Status (2026-12-17, owner): **ready to build, after `tls-key-rotation`.** Multi-tenant
instances (#149) are built. Each instance has its own owner-admin and its own
server-admin set. Nothing is shared across instances.

## What Changes

- **Two roles by scope.**
  - **Server-admin** (one instance): mints invites, creates named groups, and removes
    users.
  - **Group-admin** (one group): manages that group's members, renames it, closes it,
    and moderates it.
  - Only admins create named groups. Groups stay member-private, even from other
    admins.
- **Model A (owner-promoted).** The owner-admin is the bootstrap admin and is the only
  one who changes the server-admin set. The owner seat is permanent.
- **Group authority = `0xF0A1` as a set.** It holds sorted user ids, joined by
  newlines; one id encodes exactly as it does today. The server and clients both read
  the group's own set to decide commit authority. The server no longer treats
  `admin_username` as admin of every group. This covers the lobby, named groups and
  the channels group.
- **A server-admin is server state, never a group roster.**
  - Promoting one makes zero group commits.
  - Removing a user server-wide uses the existing external-sender Remove.
  - A lobby co-admin is a separate group-admin promotion in the lobby.
- **Version gate.** A version-6 core lists a new admin-set capability marker,
  `0xF0A6`. The server lets a group hold more than one admin only when every leaf
  lists the marker, so an old app never misreads a set as one id.
- **Owner logout unblocked.** The owner's identity device may log out when the lobby
  has another admin. The block on that logout is the "deferred until co-admins" item.
  The portable login key (recovery phrase) stays deferred, in `trust-verification`
  Part A.
- **BREAKING (wire, additive):**
  - `0xF0A1` data widens to a set.
  - New `Admin` RPCs: `PromoteServerAdmin`, `DemoteServerAdmin` and `ListAdmins`.
  - Protocol version 6.

## Capabilities

### New Capabilities
- `admin-roles`: server-admin and group-admin tiers, their scopes, Model A, the
  `0xF0A1` set and its version gate.

### Modified Capabilities
- `group-membership`: Group creation and Commit authority read the group's admin set.
- `multi-group`: Named group creation is open to any server-admin.
- `app-ui`: Log out this device lets the owner's identity device log out when the
  lobby has another admin.

## Impact

- **Proto:**
  - `admin.proto`: promote and demote a server-admin, list admins.
  - `0xF0A1` data format, plus the marker `0xF0A6`.
  - Regenerate `pb.rs`.
- **protocol/:** `group_membership.rs` (admin set, its parser, the authority check, the
  marker) and `wire_transport.rs` (version 6).
- **server/:**
  - `auth/mod.rs` and `membership/group.rs`: parse the group's `0xF0A1` per group,
    instead of the global `is_admin`.
  - `runtime/config.rs` and `bootstrap.rs`: `admin_username` stays the owner.
  - A new `server_admins` table.
  - `admin/`: RPC gates.
  - `admin/invites.rs`.
- **client/:** engine authority check, admin-set commit, and the marker in KeyPackages.
- **bridge/ + app:** manage co-admins and server-admins; the logout guard.
- **Unchanged:**
  - Attestations (`invite-verified-identity`) stay owner-signed.
  - `admin-reset` still re-seeds the lobby (`admin-recovery`).
  - Federation links stay host-access config.
- **Later:** `roster-of-record` Phase 2 swaps the plaintext ids in `0xF0A1` for
  per-group pseudonyms (owner, 2026-12-17).
- Explore basis: `docs/multi-tenant-exploration.md` §4.
