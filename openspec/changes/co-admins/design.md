## Context

Today a server has exactly one admin: `admin_username` in config, bootstrap gating on
"no active admin", and group-context `0xF0A1` carrying a single admin user id
(`protocol/src/group_membership.rs`: `admin_extension_data(admin_user_id)`,
`Committer.is_admin: bool`, `check_commit_authority` short-circuits on `is_admin`). The
owner wants two admin tiers with co-admins, resolving exploration OQ-C3.

## Goals / Non-Goals

**Goals:**
- Group authority as an admin **set** in `0xF0A1`; set-membership commit-authority check
  on both server and client.
- A server-admin **set** in server state, with Model-A owner-promotion.
- The server-admin ≠ group-roster separation (no per-group fan-out).

**Non-Goals:**
- No change to pinned-identity or strict-epoch invariants.
- No cross-server admin (that composes via `server-federation`, separately).
- Not co-signed peer succession (deferred to `trust-verification`/`replace-user`).

## Decisions

- **D1 — `0xF0A1` extension data = a sorted, newline-joined set of user ids** (was one
  id). `admin_extension_data` takes a slice; parsing splits on newline. Deterministic
  encoding keeps the group context byte-stable across devices.
- **D2 — `Committer.is_admin` becomes `admin_set.contains(committer.user)`**;
  `check_commit_authority` keeps its structure, only the admin test changes. Server and
  client share `protocol/` so both change together.
- **D3 — Group-admin change = a GroupContextExtensions commit in that group**, issued by
  an owner-admin (Model A), reusing the existing membership-commit path. Rationale:
  authority must be in the MLS-signed group context so clients verify it independently.
- **D4 — Server-admin set lives in the DB + config, never in `0xF0A1`** (resolves
  OQ-C3): promote/demote is a server-state write, zero group commits. Server-wide user
  removal rides the existing external-sender Remove (`ProposalSender::Server`), already
  always-allowed. Alternative (fan-out server-admins into every group's `0xF0A1`)
  rejected: O(groups) commits per promotion and it would breach member-privacy.
- **D5 — Only the bootstrap/owner-admin mutates the server-admin set** (Model A); a
  co-admin cannot. Bootstrap still gates on the owner-admin's presence.
- **D6 — The owner-admin seat is permanent** (resolved 2026-12-06, owner): the
  bootstrap/owner-admin cannot be demoted — not by a co-admin and not by itself. Co-admins
  are purely additive. Recovery of a lost owner-admin device stays with `admin-recovery`
  / `replace-user`, not a demote path. Rationale: a demote path is the one move that can
  strand a server with no root, and recovery already has a dedicated change.

## Risks / Trade-offs

- [Widening `0xF0A1` is a wire-format change] → version-gated; a group created at the
  new protocol version carries a set, older devices read a single id. Covered by the
  existing protocol-version ladder.
- [Two admins race on an admin-set commit] → ordinary strict-epoch race; the loser
  retries on `STALE_EPOCH`, exactly like concurrent membership commits today.
- [Server-admin powers concentrated in owner-admin (Model A)] → accepted; co-signed
  succession is a later change. Admin key-loss recovery stays with `admin-recovery`.

## Migration Plan

1. Proto/protocol: `0xF0A1` data = set; `admin.proto` promote/demote + list admins.
   Regenerate `pb.rs`.
2. `protocol/src/group_membership.rs`: admin set + authority check; tests.
3. Server: admin set in state + bootstrap; client: engine authority check.
4. Existing single-admin groups read as a one-element set — no migration of live groups;
   additive at the new protocol version.

## Open Questions

None open. Resolved 2026-12-06 (owner): the owner-admin seat is permanent (D6); recovery
stays with `admin-recovery`/`replace-user`.
