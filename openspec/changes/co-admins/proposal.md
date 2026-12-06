## Why

A server currently has exactly one admin (`admin_username`; group-context `0xF0A1`
carries a single admin id). The owner wants **two admin tiers** — server-admin (whole
server) and group-admin (one group) — with co-admins, so responsibility can be shared
without a single point of key-loss lockout. Not required for the first federation test
(a friend's server has one admin), so this is a follow-on change.

## What Changes

- **Two roles by scope:** **server-admin** (mint invites, create groups, remove users,
  federate — the whole server) and **group-admin** (manage members / rename / close /
  moderate one group). Only admins create groups; groups stay member-private even from
  other admins.
- **Roster model A (owner-promoted):** the bootstrap admin is root and promotes others;
  a compromised co-admin cannot rewrite the roster.
- **Group authority = `0xF0A1` as a SET** (sorted, newline-joined admin ids) instead of
  one id; `check_commit_authority` switches `committer.user == admin` to
  `admin_set.contains(committer.user)`. A group-admin change = one GCE commit **in that
  group only**.
- **Server-admin = server state, not a group roster.** Server-admin status is **never**
  written into per-group `0xF0A1` (no fan-out); server-wide user removal rides the
  existing server external-sender Remove. (Resolves exploration OQ-C3.)
- Pinned-key/credential checks and the strict-epoch rule are **unchanged** (an admin-set
  change is an ordinary commit; concurrent admins race + retry on `STALE_EPOCH`).
- **BREAKING (wire, additive):** `0xF0A1` extension data format widens to a set; admin
  promote/demote RPCs.

## Capabilities

### New Capabilities
- `admin-roles`: the two-tier server-admin / group-admin model, scopes, and Model-A
  promotion; the server-admin-vs-group-admin authority split.

### Modified Capabilities
- `group-membership`: `0xF0A1` as an admin **set**; `check_commit_authority` set-
  membership check; group-admin promotion as a GCE commit.

(The server-admin set in server state and admin-scoped invites are new behavior,
captured as ADDED requirements under `admin-roles`; `server-runtime` and
`device-identity` code is touched but their spec requirements are not re-stated here.)

## Impact

- **Proto:** `admin.proto` (promote/demote, list admins), `group_membership` ext-data
  format. Regenerate `pb.rs`.
- `protocol/src/group_membership.rs` (admin set + authority check), `server/` admin +
  membership modules, `client/` engine authority check (both sides check).
- `server/src/runtime/config.rs`/`bootstrap.rs` (server-admin set vs single admin).
- Depends on nothing in `server-federation`, but cross-server co-admins **compose** with
  it (a shared group's admin set may include `@peer` admins).
- Explore basis: `openspec/changes/multi-tenant-server/exploration.md` §4.
