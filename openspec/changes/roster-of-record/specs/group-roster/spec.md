## ADDED Requirements

### Requirement: Roster of record
The server SHALL keep, for each group, an explicit record of its intended membership —
`(group_id, member_ref, role, added_at, removed_at)` — that is authoritative for who
should be in the group, separate from the MLS tree (`mls_members`), which is the
cryptographic realization. The server SHALL write this record only on an explicit add,
an explicit remove, or a re-key, and SHALL NOT change it for a device's deliverability
(group-membership: Liveness never shrinks a group). An add SHALL set `added_at` and
clear any `removed_at`; a remove SHALL set `removed_at`; the entry SHALL persist as a
tombstone so the record shows who was removed and when. The server enforces this.

#### Scenario: Offline member stays in the roster
- **WHEN** a member's only device goes offline and the server marks it undeliverable
- **THEN** the member's roster entry keeps `removed_at` null, so the member is still
  recorded as belonging to the group

#### Scenario: Explicit remove tombstones the entry
- **WHEN** an admin removes `thalasserykalaapam` from a named group
- **THEN** the roster entry's `removed_at` is set and the entry is kept, not deleted

#### Scenario: Inactivity does not touch the roster
- **WHEN** the inactivity sweep marks a member undeliverable
- **THEN** no roster entry is added, removed or tombstoned

### Requirement: Pseudonymous member reference
A roster entry SHALL identify its member by a per-group pseudonym, `member_ref`, and
never by a username. The `member_ref` SHALL be derived by the member's device from the
user's identity secret key and the `group_id` (device-identity: Per-group member
pseudonym), so that the same user's refs in two different groups cannot be linked and
no `member_ref` can be mapped to a username by the server. The user's first device
derives the ref and distributes it to the user's other devices over the encrypted
own-device channel (design D2a); a device that lacks the identity key presents a ref it
was given, not one it derived. A device SHALL present its `member_ref` with a
`MemberRefProof` — a signature over the `member_ref` and `group_id` under the device's
own auth key — and the server SHALL record a ref only after that signature verifies
against the device's pinned certificate. The server SHALL NOT compute or invert a
`member_ref`. The client derives and proves it; the server verifies the proof and
stores only the opaque value.

#### Scenario: Unlinkable across groups
- **WHEN** one user is a member of both a named group and a DM
- **THEN** their `member_ref` differs between the two, and the server cannot tell the
  two entries belong to the same user

#### Scenario: Forged ref rejected
- **WHEN** a device presents a `member_ref` with a signature that does not verify under
  its pinned identity key
- **THEN** the server rejects it and records nothing

### Requirement: Reconciler surfaces drift
The server SHALL, in its sweep, compare each group's roster of record against its MLS
tree and SHALL raise a prompt for every difference, and SHALL commit nothing itself. A
member active in the roster but absent from the tree SHALL raise a re-add prompt on the
devices that may re-add into that group (group-membership: Manual re-add by explicit
action); a non-revoked leaf present in the tree but absent from the roster SHALL raise
a remove prompt. A revoked leaf SHALL stay on the existing eviction path
(group-membership: Revoked devices leave every group), not the drift prompt. The
reconciler SHALL be idempotent: a standing prompt SHALL NOT be duplicated each sweep.
The server surfaces drift; a person closes it.

#### Scenario: Missing member is surfaced, not silently restored
- **WHEN** a group's roster lists a member whose leaf is not in the tree
- **THEN** the reconciler raises a re-add prompt on the admin's (or the DM peer's)
  device and commits no Add

#### Scenario: A collapse cannot hide
- **WHEN** every non-owner leaf is somehow gone from a named group whose roster still
  lists them
- **THEN** the reconciler raises a re-add prompt for each, so the drift is visible to
  the admin rather than appearing as an empty group

#### Scenario: No duplicate prompts
- **WHEN** the same drift persists across several sweeps
- **THEN** the reconciler keeps a single standing prompt rather than one per sweep

### Requirement: Phased adoption
The change SHALL land in two phases so the privacy-critical leak is closed without
blocking on the open pseudonym decisions. Phase 1 SHALL add the roster of record and
SHALL identify DMs by two `member_ref`s instead of the plaintext usernames the server
stores today. Phase 2 SHALL pseudonymize the remaining identifiers — lobby and named
membership, the admin designation, and the device-to-member mapping — and address
presence co-membership. Each phase SHALL be independently deployable and SHALL leave
the server able to route and reconcile. The server and client enforce their part of
whichever phase is deployed.

#### Scenario: Phase 1 removes the DM username leak
- **WHEN** Phase 1 is deployed and Alice opens a DM with Bob
- **THEN** the server stores two `member_ref`s for the DM and no usernames for it

#### Scenario: Phase 2 is gated on owner decisions
- **WHEN** Phase 2 would pseudonymize the admin designation and presence
- **THEN** it ships only after the owner settles the open decisions recorded in the
  proposal, and Phase 1 stands on its own until then
