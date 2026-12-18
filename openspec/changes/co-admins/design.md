## Context

Today each server instance has one admin:

- `admin_username` in its config.
- Bootstrap gates on "no active admin".
- The lobby, every named group and the channels group name that user in `0xF0A1`.

The client reads `0xF0A1` (`client/src/mls/verify.rs`). The server does not. It sets
`is_admin = username == config.admin_username` in `server/src/auth/mod.rs` and passes
it into the commit rule in `server/src/membership/group.rs`, so the server treats the
admin as admin of every group. The shared rule in `protocol/src/group_membership.rs`
takes `is_admin: bool`.

More single-admin code paths:

- `PutAttestation`: the signer must be `admin_username` (`server/src/verified_identity.rs`).
- `admin-reset` (`runtime/admin_reset.rs`).
- Bootstrap (`runtime/bootstrap.rs`).
- The reusable invite row (`admin/invites.rs`).
- The app's logout guard (`app-ui`: Log out this device).

Multi-tenant instances (#149, `server-instances`) run one process per instance, each
with its own DB and `admin_username`. Everything here is per instance.

## Goals / Non-Goals

**Goals:**
- Group authority comes from each group's own admin set in `0xF0A1`, and the server
  and the client check it the same way.
- A server-admin set in server state, changed only by the owner-admin (Model A).
- No fan-out: promoting a server-admin makes no group commit.
- No old app misreads a multi-admin group.
- The owner's identity device can log out once the lobby has another admin.

**Non-Goals:**
- No change to pinned-identity, strict-epoch or external-sender rules.
- No cross-server admin. It composes later with `server-federation` (parked).
- No co-signed succession of the owner seat (`replace-user` scopes it out).
- No co-admin attestations: `VERIFIED_IDENTITY` stays signed by the owner-admin,
  because clients verify it against the owner's pinned key.
- No change to `admin-reset`. It still re-seeds the lobby. Skipping the re-seed when a
  lobby co-admin exists is a possible later change.
- No pseudonymous admin ids. That is `roster-of-record` Phase 2.
- Federation links stay host-access config (`server-federation`). "Federate" is not a
  server-admin power.

## Decisions

- **D1: `0xF0A1` data = sorted, newline-joined user ids.**
  - `admin_extension_data` takes a slice. A parser returns a set and rejects an empty
    set, a duplicate, or unsorted input.
  - A one-admin set encodes byte-for-byte as it does today, so live groups need no
    migration.
- **D2: The authority test is "the committer's user is in this group's set".**
  - `Committer.is_admin` is derived from the group's own `0xF0A1` on both sides.
  - The server parses `0xF0A1` from the group context it already holds, per group.
  - This removes the global `is_admin`. The owner is admin of a group only if it is in
    that group's set, which is already true for every group the owner created.
- **D3: A group-admin change is a GroupContextExtensions commit in that group only.**
  It goes through the existing membership-commit path. The authority lives in the
  MLS-signed context, so clients check it independently.
- **D4: The server-admin set lives in the DB, never in `0xF0A1`.**
  - A `server_admins` table holds user ids. The config `admin_username` is the owner
    and is implicitly a member.
  - Promote and demote are server-state writes with zero group commits.
  - Removing a user server-wide stays on the external-sender Remove.
  - Rejected: writing server-admins into every group's `0xF0A1`. It costs O(groups)
    commits per promotion and breaks member-privacy.
- **D5: Only the owner-admin changes the server-admin set (Model A).**
  - `PromoteServerAdmin` and `DemoteServerAdmin` from anyone else return
    `PERMISSION_DENIED`.
  - Bootstrap still gates on the owner-admin.
- **D6: The owner-admin seat is permanent** (owner, 2026-12-06).
  - Nobody can demote it, including the owner.
  - Recovery stays with `admin-recovery` and `replace-user`.
- **D7: A group's admins change that group's admin set** (refresh, 2026-12-17).
  - The 2026-12-06 text said "issued by an owner-admin". Any group-admin can already
    commit any proposal in its group, including Remove of everyone, so limiting
    admin-set changes to the owner adds no safety. It would also leave named groups
    created by a co-admin with no way to promote.
  - Server-admin powers (D5) stay owner-only.
- **D8: Who creates which group.**
  - Any server-admin may call `Admin.CreateNamedGroup` and becomes that group's first
    admin.
  - The system singletons, the lobby (`Admin.CreateGroup`) and the channels group
    (`Admin.CreateChannelsGroup`), stay owner-only. They are created once at bootstrap
    and again after `admin-reset`.
- **D9: Version gate with a capability marker `0xF0A6`** (refresh, 2026-12-17).
  - An old (v≤5) core parses `0xF0A1` as one id, so a two-id set would look like a
    bogus admin and break its commit checks.
  - A version-6 core lists `0xF0A6` (no data) in its KeyPackage capabilities, the same
    way `0xF0A5` gates channels.
  - The server refuses a commit that leaves `0xF0A1` with more than one id unless every
    leaf lists `0xF0A6`.
  - It refuses an Add of a leaf without `0xF0A6` to a group whose set has more than
    one id.
  - A version-6 core uploads fresh KeyPackages once after upgrade.
  - The app shows "update the app" to an admin whose promotion is blocked by an old
    leaf.
- **D10: Plaintext ids now, pseudonyms later** (owner, 2026-12-17).
  - `0xF0A1` names user ids in the clear. The server already knows the single admin
    today.
  - `roster-of-record` Phase 2 (its D2) will swap the ids for per-group `member_ref`s.
    D1's set format holds either.
- **D11: A lobby co-admin unblocks owner logout** (owner, 2026-12-17).
  - The app lets the owner's identity device log out, after a blocking warning, only
    when the lobby's `0xF0A1` holds another user.
  - The lobby keeps a committer, so new users are still added and the group still
    works. The owner comes back through `admin-reset` as today.
  - A portable login key (recovery phrase that re-derives the identity key) is
    `trust-verification` Part A, still deferred.
- **D12: Promoting a server-admin does not touch the lobby.**
  - The owner's app offers "also make lobby admin" next to the promotion. That is a
    separate D3 commit in the lobby. The channels group keeps the owner as its only
    admin in this change (implementation, 2026-12-18): the app has no handle on the
    hidden channels group, and channel create/archive stay with the channels group's
    admins. A channels co-admin is a follow-up.
  - Without it, a co-server-admin can mint invites, but only a lobby admin's device
    adds the new user (`group-membership`: Automatic add of new users).

- **D13: An admin-set commit carries `RequiredCapabilities`** (implementation,
  2026-12-18).
  - OpenMLS 0.9 refuses a GroupContextExtensions proposal unless every private
    extension in it is listed in a `RequiredCapabilities` extension in the same
    proposal (`ExtensionNotInRequiredCapabilities`). The commit adds one listing every
    private extension of the group's context (`0xF0A1` and its kind markers).
  - Every current leaf already lists those types (they gate joining each kind), so
    this changes no membership.
- **D14: A device counts as v6 by its leaf or its newest last-resort KeyPackage**
  (implementation, 2026-12-18).
  - A leaf keeps the capabilities of the KeyPackage it joined with until it is
    replaced, so an upgraded device's old leaf still lacks `0xF0A6`.
  - The server records per uploaded KeyPackage whether it lists `0xF0A6`. A leaf
    counts as capable if its own capabilities list it, or the device's last-resort
    KeyPackage does (a v6 core re-uploads once on upgrade, D9).
  - The server caches each group's set in `mls_groups.admin_set` so the stream and
    readd paths need not load group state.
- **D15: Per-group admins drive every former "the admin" check** (implementation,
  2026-12-18).
  - Join and readd helpers, the inactivity Removes, moderation deletes, blob deletes,
    channel directories and group settings all use the group's own set.
  - `DemoteServerAdmin` of the owner returns `FAILED_PRECONDITION` for any caller; it
    is checked before the owner gate so a non-owner learns the seat is permanent too.
- **D16: `GetSelf` names the owner** (implementation, 2026-12-18).
  - Members verify attestations against the owner's key and send reports to the
    owner. With more than one lobby admin they can no longer read the owner from
    `0xF0A1`, so `GetSelfResponse.owner` carries it and the device stores it
    (`account.owner_user_id`, client migration 0033), refreshed on each connect with
    the server-admin flag.

## Risks / Trade-offs

- [Server now parses `0xF0A1` on every admin-path commit] → it already holds the group
  context; parsing is a small byte split. Tests cover a non-admin in a group the owner
  is not in.
- [A forged or malformed set] → the parser rejects it, and the server rejects a GCE
  commit whose new `0xF0A1` fails to parse or is empty (`POLICY_VIOLATION`).
- [Two admins race on an admin-set commit] → ordinary strict-epoch race; the loser
  retries on `STALE_EPOCH`.
- [An old leaf blocks a promotion] → accepted; the app names the cause (D9).
- [Server-admin powers concentrated in the owner (Model A)] → accepted.

## Migration Plan

1. Proto: the `Admin` RPCs, and protocol version 6. Regenerate `pb.rs`.
2. `protocol/`:
   - Set encode and parse.
   - The marker.
   - The authority check against the set.
3. Server:
   - The `server_admins` table and migration.
   - Per-group `0xF0A1` authority.
   - RPC gates.
   - Marker enforcement.
4. Client:
   - Authority check.
   - The marker in KeyPackages and a one-time re-upload.
   - Admin-set commits.
5. Bridge and app: co-admin and server-admin screens, and the logout guard.
6. Live groups keep their one-id `0xF0A1`, so no data migration is needed.

## Open Questions

None open.
