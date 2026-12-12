# Design — roster-of-record

## D1. Three sources of truth, layered

```mermaid
flowchart LR
  I[Roster of record\nintent: who should be in\nper-group member_ref] -->|reconciler diffs| T[MLS tree\nmls_members\ndevice_id]
  T -->|drift| P[admin / peer prompt]
  P -->|explicit confirm| C[commit Add / Remove]
  C --> T
```

The roster is authoritative for intent; the tree is the cryptographic realization.
The reconciler only *surfaces* the diff — it never closes it silently (change
`membership-liveness-split`, Manual re-add). This is what makes a collapse impossible:
the roster still lists the member, so the drift is visible and fixable, not lost.

## D2. member_ref derivation (open — owner picks the PRF)

`member_ref(user, group) = HMAC(sk_identity_user, group_id)`, truncated to 16 bytes.

- Deterministic → the user's device always recomputes the same value → it can prove
  membership and "find its way back" with no server-stored secret.
- Unlinkable → distinct `group_id` ⇒ independent refs; the server cannot correlate a
  user across groups, nor invert a ref to a username (no key).
- Presented, not asserted → the device sends the ref with a signature over
  `(ref, group_id, device cert)`; the server checks the signature verifies under the
  device's pinned identity key, so a device cannot claim another user's ref.
- **Not** `hash(username + password)`: there is no password in this system (identity =
  OS-keychain keys), and a password-derived value stored server-side is an offline
  dictionary target. Rejected.

Rotation: a re-key (new identity key) changes `sk_identity_user`, so the ref rotates.
The roster entry's `member_ref` is updated in the re-key transaction; the old ref is
removed. Otherwise the old and new refs are linkable by timing.

## D3. What the server can and cannot learn

| Fact | Before | After Phase 2 |
|---|---|---|
| device D is in group G | yes (required for routing) | yes (unavoidable) |
| the username behind D | yes (`devices.username`) | no |
| A and B share a DM, by name | yes (`dm_user_a/b`) | no (two refs) |
| user X is in groups G and H | yes (join on username) | no (refs differ) |
| who the admin is | yes (`0xF0A1` user id) | open — D2 of proposal |

Achievable: unlinkability. Not achievable: hiding that a device is in a group — the
server is a fan-out relay and must route to it. State this boundary plainly to avoid
over-promising.

## D4. Reconciler

Runs in the sweep. For each open group: `roster_active = {member_ref: not removed}`;
`tree = {member_ref(leaf)}` (the server maps a leaf to its ref via the signed
presentation recorded at Add time). Diff:

- in roster, not in tree → **missing**: raise the re-add prompt (admin / peer).
- in tree, not in roster → **extra**: raise the remove prompt (likely a revoked leaf
  already handled, or a stale leaf) — never auto-removed unless it is a revoked leaf.
- The reconciler writes no commit. It only enqueues prompts. Idempotent: a standing
  prompt is not duplicated.

## D5. Phasing

- **Phase 1 (build-ready).** Add the `group_membership` table. For DMs, store two
  `member_ref`s and stop writing `dm_user_a/dm_user_b`; a migration backfills refs for
  existing DMs from the devices' identity keys (the server has the public keys; the
  ref needs the secret key — so the backfill is client-assisted on next connect, or
  Phase 1 keeps a transitional nullable username alongside the ref). Open: backfill
  mechanics (D5 of proposal).
- **Phase 2.** Pseudonymize lobby/named membership, the admin designation (D2),
  device→member mapping, and address presence (D3). Larger; gated on the open
  decisions.

## D6. Why not store the roster inside encrypted messages

Membership intent must be server-visible to route and to run the reconciler; it is
not content. It is the one membership fact the server legitimately holds. Keeping it
pseudonymous is the privacy control, not hiding it from the server.
