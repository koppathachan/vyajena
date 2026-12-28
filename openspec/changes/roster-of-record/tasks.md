## 1. Proto

- [ ] 1.1 `proto/vyajena/v1/dms.proto`: `OpenDm` and the DM roster carry two
  `member_ref` (bytes, 16) instead of usernames.
- [ ] 1.2 `proto/vyajena/v1/membership.proto`: a roster entry message
  `(group_id, member_ref, role, added_at, removed_at)`; a `MembershipDrift` the
  reconciler reports to an admin/peer device.
- [ ] 1.3 `proto/vyajena/v1/keys.proto`: a `MemberRefProof` — the `member_ref`, the
  `group_id`, and a signature over both under the device's identity key.
- [ ] 1.4 `cargo run -p pbgen` and commit the regenerated `pb.rs` files.

## 2. Spike — member_ref derivation (design D2)

- [ ] 2.1 `spikes/member-ref/`: derive `HMAC(sk_identity, group_id)` in the core,
  show two groups yield unlinkable refs and a re-key rotates the ref; record the PRF
  choice and rotation result in `design.md` D2. Delete the spike after.

## 3. Server: roster table + store (Phase 1)

- [ ] 3.1 DB migration: `group_membership(group_id, member_ref, role, added_at,
  removed_at)` with a PK on `(group_id, member_ref)`; DM `member_ref_a/b` columns on
  `mls_groups`; keep `dm_user_a/b` nullable transitionally (design D5).
- [ ] 3.2 `membership::roster`: insert on an explicit add, set `removed_at` on an
  explicit remove, update `member_ref` on a re-key; never written by the inactivity
  path.
- [ ] 3.3 `dms`: open and address a DM by the two `member_ref`s; `MemberRefProof`
  checked against the presenting device's pinned identity key before an Add is
  recorded.

## 4. Server: reconciler (design D4)

- [ ] 4.1 `messaging::sweep`: per open group, diff `group_membership` (active) against
  the leaf refs in `mls_members`; emit a `MembershipDrift` prompt for each missing or
  extra member. Commit nothing. Idempotent.
- [ ] 4.2 A missing member raises the re-add prompt on the devices that may re-add
  (group-membership: Approved devices return without a person); an extra non-revoked leaf
  raises a remove prompt; a revoked leaf stays on the existing eviction path.

## 5. Client + app

- [ ] 5.1 Core: derive and present `MemberRefProof` on every join/add; store the local
  mapping of its own refs.
- [ ] 5.2 App: a membership screen that shows roster-vs-tree drift and the
  explicit re-add / remove actions the reconciler raised.

## 6. Invariant + docs

- [ ] 6.1 `openspec/config.yaml` and `docs/architecture-decisions.md`: the server's
  stored per-group state lists the roster; "for a DM the two usernames" becomes "two
  per-group member refs"; add the unlinkability boundary (design D3) and a Mermaid of
  the three-layer model (D1).

## 7. Tests

- [ ] 7.1 `client/tests/member_ref.rs`: unlinkable across groups; rotates on re-key;
  a forged ref (signature under a different key) is rejected.
- [ ] 7.2 `server/tests/roster.rs`: roster written only by explicit add/remove/re-key,
  never by inactivity; a DM opens and routes by `member_ref`; the reconciler reports
  a missing member as drift and commits nothing.
- [ ] 7.3 `cargo test --workspace --locked` green; fmt + clippy clean; `buf lint` and
  `buf breaking --against '.git#branch=main'` pass.
- [ ] 7.4 `openspec validate roster-of-record --strict` passes.

## 8. Phase 2 (deferred — owner decisions D1–D4)

- [ ] 8.1 Pseudonymize lobby/named membership, the `0xF0A1` admin designation, the
  device→member mapping, and address presence co-membership. Specced further once the
  owner settles D1–D4.
