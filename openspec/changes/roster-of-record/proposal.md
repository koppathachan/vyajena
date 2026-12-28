## Why

The server has no record of who *should* be in a group. It stores only the realized
MLS tree (`mls_members`, keyed by `device_id`) and, for DMs, the two usernames in
clear (`mls_groups.dm_user_a` / `dm_user_b`). Two consequences:

- **No intent to reconcile to.** When the tree loses a member, nothing says the member
  belonged there, so there is no target state to restore and no way to tell a correct
  shrink from a wedge. Change `membership-liveness-split` stops liveness from shrinking
  a group; this change gives the reconciler the intent it drives the tree toward.
- **The server reads the social graph in plaintext.** `users.username` is the primary
  key, `devices.username` maps every device to a name, and a DM stores both
  usernames as strings. A server or database compromise yields who talks to whom,
  directly. The owner wants the server unable to build that graph.

## What Changes

Owner decision locked 2026-12-12: hide usernames from the roster via per-group
pseudonyms — the goal is **unlinkability** (the server cannot link a member across
groups or to a global username), not anonymity (the server still routes ciphertext to
a device, so it always knows a device is in a group).

- **Roster of record** (`group-roster`, new capability). The server stores an explicit
  per-group membership intent — `(group_id, member_ref, role, added_at, removed_at)` —
  mutated only by an explicit add, remove or re-key, never by liveness. It is
  authoritative for "who should be in"; `mls_members` remains the cryptographic
  realization.
- **Pseudonymous member ref** (`group-roster`: Pseudonymous member reference;
  `device-identity`: Per-group member pseudonym, new). `member_ref` is a per-group
  pseudonym a device derives from its user's identity secret key and the `group_id`
  (`HMAC(identity_secret_key, group_id)`), presented with a signature, never computed
  or inverted by the server. The same user is unlinkable across two groups; the server
  cannot map a `member_ref` to a username.
- **Reconciler surfaces drift, never commits** (`group-roster`: Reconciler surfaces
  drift). A sweep diffs the tree against the roster per group and raises admin- or
  peer-facing prompts — a member in the roster but missing from the tree is a re-add
  prompt; a leaf in the tree but not the roster is a remove prompt — and it commits
  nothing itself (Approved devices return without a person, change
  `membership-liveness-split`).
- **Phased** (`group-roster`: Phased adoption). Phase 1 adds the roster table and
  moves DM identification off plaintext usernames onto `member_ref`s (build-ready, no
  crypto research). Phase 2 pseudonymizes the remaining identifiers (device→member
  mapping, admin designation, presence co-membership) — larger, with the open
  decisions below.

## Open decisions (owner)

- **D1 PRF + rotation.** Exact derivation (HMAC-SHA256 vs HKDF) and whether a re-key
  rotates `member_ref` (it must, or a re-keyed user is re-linkable to their old ref).
- **D2 Admin designation.** The `0xF0A1` admin extension names the admin's *user id*
  in the group context — a plaintext username in encrypted-but-server-relayed state.
  Pseudonymize it, or accept the single admin is known? Drafted: pseudonymize in Phase 2.
- **D3 Presence.** Presence is per-user and server-stored (`presence`); co-membership
  snapshots name users. Unlinkable presence is a separate, possibly incompatible, change.
- **D4 replace-user / revoke across groups.** Evicting a re-keyed leaf in every group
  (`group-membership: Revoked devices leave every group`) needs to find a user's leaves
  across groups; under pseudonyms that needs a user→refs index the server can use
  without learning the username. Drafted: a sealed index the admin's device maintains.
- **D5 Phase-1 scope.** Phase 1 de-plaintexts DMs only (the worst leak); lobby/named
  membership stays device-keyed (no username column there today) until Phase 2.

## Proto

- `proto/vyajena/v1/dms.proto`: `OpenDm` and the DM roster carry two `member_ref`
  values, not usernames.
- `proto/vyajena/v1/membership.proto`: group roster entries carry `member_ref` and
  `role`.
- `proto/vyajena/v1/keys.proto`: a signature binding a `member_ref` to the presenting
  device's identity key.

## Impact

- Affected specs: new `group-roster`; `group-membership` (Membership state on the
  server); `direct-messages` (DM members); `device-identity` (Per-group member
  pseudonym, new).
- Affected code: `server/src/membership/` (new roster store + reconciler),
  `server/src/dms/mod.rs`, `server/src/messaging/sweep.rs`, a new DB migration for the
  roster table and the DM `member_ref` columns; `client/src/identity/` (pseudonym
  derivation), `client/src/membership/`, `bridge/` + app for the drift/re-add prompts.
- Invariant touch: `openspec/config.yaml` and `docs/architecture-decisions.md` —
  "for a DM the two usernames" in the server's stored state becomes two `member_ref`s;
  add the roster to the list of what the server stores.
- Needs a DB-schema migration, a server deploy and an app release. Proto-first.
- Stacked on `membership-liveness-split` (the reconciler relies on "liveness never
  ends a membership" and on manual re-add).
