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

## D2. member_ref derivation (PRF settled; multi-device derivation OPEN)

`member_ref(user, group) = HMAC-SHA256(sk_identity_user, group_id)`, truncated to 16
bytes. Owner confirmed the PRF = HMAC (2026-12-12).

Spike result (`spikes/member-ref/`, run then deleted): the derivation is

- **Deterministic** → the same seed + `group_id` recomputes the same ref, with no
  server round-trip and no stored secret beyond the identity key.
- **Unlinkable across groups** → distinct `group_id` ⇒ independent refs; the server,
  holding both, cannot correlate a user across groups nor invert a ref to a username.
- **Rotating on re-key** → a new identity key ⇒ a new ref in every group. The roster
  entry's `member_ref` is updated in the re-key transaction and the old ref removed, or
  the old and new refs are linkable by timing.
- **Proof binds the ref to a device** → the device signs `(member_ref, group_id)` under
  its key; a signature under another key is rejected. (See the open question below on
  WHICH key signs.)
- **Not** `hash(username + password)`: there is no password in this system (identity =
  OS-keychain keys), and a password-derived value stored server-side is an offline
  dictionary target. Rejected.

### D2a. OPEN BLOCKER — a user's secondary devices cannot derive their own ref

The spike surfaced the real unknown. `member_ref` needs the user identity SECRET
(`sk_identity_user`). In vyajena that key lives **only on the user's first device**
(`client/src/identity/keys.rs`: "the user identity key, if this device holds it (the
user's first device)"; `Client::holds_identity_key`). A device added by linking
(`link_request` / `complete_link`) has its own device auth + MLS keys but **not** the
user identity secret. So a linked secondary device can SIGN a proof with its device
key, but cannot DERIVE its user's `member_ref` at all.

This breaks the spec as written — "a device SHALL derive its user's per-group pseudonym
… using only key material already in the OS key store" — for every device that is not
the user's first. A DM holds devices of both users, several per user; each added device
is required to present its ref before the Add is recorded. Alice's laptop (no identity
key) cannot produce Alice's ref.

Resolution is an owner decision (it changes the proto shape, the server routing and the
client), so it is not taken here. Options:

- **(A) Per-user ref, distributed.** The first device derives each group's ref and
  hands it to the user's other devices over the existing encrypted device-link / own-
  device channel. Secondary devices store the given ref and sign proofs with their own
  device key. Keeps "two refs per DM"; adds a distribution + storage step and a trust
  note (a linked device learns its own refs, not the identity secret).
- **(B) Per-device ref.** Derive from the device key instead. Every device computes its
  own ref with no sharing — but a DM then carries up to 2N refs, not two, and the roster
  holds one entry per device, not per member. Changes the proto and the "two refs"
  model throughout.
- **(C) Share the identity secret to linked devices.** Rejected on its face: it
  contradicts the current model (only the first device signs device links) and widens
  the blast radius of a single device compromise.

Recommendation: (A). It preserves the per-member roster and the two-ref DM the specs
are written around, and the distribution channel (own-device MLS group / link payload)
already exists. But this is the owner's call.

**DECISION (owner, 2026-12-12): Option A.** The user's first device (the one holding
`sk_identity_user`) derives each group's `member_ref` and distributes it to the user's
other devices over the existing encrypted own-device channel (the self-group the user's
devices share; the link-completion payload for a device linked after the group was
joined). A secondary device stores the refs it is given and does not derive them. Every
device — first or linked — signs its `MemberRefProof` over `(member_ref, group_id)`
with **its own device auth key**, and the server verifies that signature against the
presenting device's pinned certificate. So the proof authenticates "a device of this
user vouches this ref," which is exactly what the server needs to record an Add; the
ref's *correctness* (that it equals `HMAC(sk_identity_user, group_id)`) is guaranteed by
the first device, which is the only party that can compute it. The identity secret is
never shared (that is option C, rejected); only the derived per-group refs travel, and
a linked device learning its own group refs reveals nothing it is not already a member
of. The device-identity spec is amended accordingly: a device obtains its ref by
derivation (if it holds the identity key) or by receiving it over the own-device channel
(otherwise), and in both cases presents it under its own device key.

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

## D7. Proof transport: `Keys.PresentMemberRef` (owner-confirmed 2026-12-12)

The spec requires the server to record a `member_ref` only after its `MemberRefProof`
verifies, but no existing wire carries the proof: named-group Adds ride inside a
`COMMIT`, and the added device is not the committer, so the committer cannot produce
another device's proof. Binding the ref to the MLS commit is therefore wrong. Instead a
device presents its own ref out of band:

- New RPC `Keys.PresentMemberRef(group_id, MemberRefProof)`. Idempotent. The server
  verifies the signature against the **calling device's** pinned certificate and upserts
  the roster ref `(group_id, member_ref)` with `role` for that device's user. It never
  derives or inverts the ref.
- A device calls it for each group it belongs to, on join and after a re-key. Under
  Option A (D2a) the first device derives every ref and distributes it to the user's
  other devices over the own-device channel; each then calls `PresentMemberRef` under
  its own device key.
- For immediacy a DM caller also carries its own proof in `CreateDmRequest`, so the
  DM's first ref is recorded at open time without a second round-trip.

Decoupling the proof from the commit is also the safest shape: the proof authenticates
"a device of this user vouches this ref under its own key," which is exactly what the
server needs, and it touches neither the commit-authority rules nor the MLS path.

## D8. The join→present race (reconciler must not flash a remove-prompt)

A device is in `mls_members` (its Add committed) before its `PresentMemberRef` arrives,
so for that window its leaf has no roster ref. The reconciler MUST treat such a leaf as
**pending presentation**, not **extra**: a normal join must never raise a spurious
remove-prompt. In Phase 1 the server still knows `device → user` (lobby/named stay
device-keyed, D5), so a leaf whose device belongs to a user the roster still lists as a
member is pending, not drift. The remove-prompt fires only for a non-revoked leaf whose
device's user is **not** a current member of the group per the roster. A revoked leaf
stays on the existing eviction path, never the drift prompt. Covered by a test that a
plain join raises no remove-prompt.

## D9. Phase 1 as built (sub-commit `roster: proto+core+store+reconciler`)

- **Store.** Two additive tables (migration `0015_roster.sql`): `group_membership`
  `(group_id, member_ref, role, added_at, removed_at)` is the roster of record;
  `member_ref_devices (group_id, device_id, member_ref)` is the device→ref map a device
  presents, kept after its leaf leaves so a missing member still maps back to a device to
  re-add. `server::membership::roster` owns all writes.
- **Explicit-remove chokepoint.** Rather than hook each remove handler, the tombstone
  lives in `auth::revoke_device` — the one primitive every explicit remove goes through
  (`Admin.RemoveUser`, account deletion, a single-device revoke). It tombstones the ref
  only when no non-revoked device still holds it, so a ref shared by another live device
  (Option A) stays active. Inactivity never calls `revoke_device`, so it never tombstones.
- **Reconciler pending rule (refines D8).** Implemented without a `device → user` lookup:
  a tree leaf that has **not** presented a ref is pending (skipped); a leaf whose presented
  ref is not an active roster member is `extra`; an active roster ref with no presenting
  leaf is `missing` (re-add the device from `member_ref_devices`). This is privacy-forward
  (no user mapping) and still never flashes on a normal join, since a just-added leaf has
  no ref yet. `roster::reconcile` reads only; the sweep turns its `Drift` into advisory
  `RejoinNotice` / `RemovePrompt` frames to admin devices and commits nothing.
- **Client core.** `protocol::group_roster` holds the shared derivation + proof;
  `client::membership::member_ref_proof` builds the proof; the engine's
  `present_member_ref` derives (first device only, per Option A) and calls the RPC. It is
  wired best-effort into the main-group join (`on_welcome`). Not presenting is safe: the
  reconciler treats an unpresented leaf as pending, never as drift.
- **DM by ref (sub-commit `roster: DM by ref`).** `CreateDmRequest` carries an optional
  `member_ref_proof`; the server verifies it against the caller's certificate and records
  the caller's DM ref in the roster at open time (D7), with no extra round-trip. Migration
  `0016` adds nullable `member_ref_a`/`member_ref_b` to `mls_groups` beside the
  transitional `dm_user_a`/`dm_user_b` (D5); the caller's ref fills the slot of its side of
  the pair. `MemberRefProof` moved from `keys.proto` to `membership.proto` so both the
  `Keys.PresentMemberRef` RPC and `CreateDm` share it.
- **App screen (sub-commit `roster: app screen`).** The reconciler's `RemovePrompt` frame
  now reaches the app: the core emits `Event::RemovePrompt`, the bridge maps it to
  `CoreEvent::RemovePrompt`, and a `RemovePromptHost` (beside `ReaddPromptHost` in the
  shell) shows an advisory dialog an admin confirms, calling the existing
  `remove_from_group`. Nothing changes until the admin acts. Named-group auto-presentation
  on join and the Option A own-device ref distribution to linked devices remain follow-ups
  (safe to defer: the reconciler treats an unpresented leaf as pending).
