## 1. Reproduce

- [ ] 1.1 `server/tests/liveness_membership.rs::inactivity_never_removes`: red on
  today's server — a member device marked inactive (7-day and full-queue paths) must
  leave the group's `mls_members` unchanged and have no `pi_removes` row. Red now
  because the server issues the Remove.
- [ ] 1.2 `server/tests/liveness_membership.rs::small_group_survives_offline_peer`:
  two-device named group; one device goes offline and is marked inactive; the other
  (the owner) connects and commits nothing that shrinks the group. Reproduces the
  small-group collapse; red now.

## 2. Server: inactivity is delivery-only

- [ ] 2.1 `inactivity::needing_proposal` returns only revoked devices, not inactive
  ones — drop the `inactive_devices` arm. The sweep and `reissue_removes` then only
  ever propose Removes for revoked/re-keyed leaves.
- [ ] 2.2 `write::mark_inactive` and `messaging::Per-device queues`: on a full queue
  or the 7-day sweep, stop queueing and drop queued entries, but issue no Remove and
  write no `pi_removes` row.
- [ ] 2.3 Remove the server's "commit pending inactivity proposals on connect" path;
  no inactivity proposal exists to commit.

## 3. Server: re-add is manual, never auto

- [ ] 3.1 `connect_info` (stream.rs): a returning undeliverable device is told it is
  undeliverable and since when (durable notice kept), but the server sends no rejoin
  notice that a device acts on without a person. The rejoin notice becomes an
  admin-facing prompt only.
- [ ] 3.2 `Keys.RequestReadd` still accepted and scoped to a `group_id`, but its
  effect is to raise an admin/peer re-add prompt, not to authorise a silent commit.
  The server commits no membership change itself (it never did; assert it cannot).
- [ ] 3.3 `Admin is told when a member goes inactive`: the notice names the user and
  carries a re-add affordance; nothing changes the group until the admin acts.

## 4. Client + app: confirmation in the loop

- [ ] 4.1 Core: a stuck device may send `RequestReadd`; it does NOT auto-commit an Add
  on receiving a rejoin notice. The re-add commit is driven by an explicit app action.
- [ ] 4.2 App: a re-add prompt (admin in lobby/named; peer in a DM) naming the user and
  device, with an explicit confirm; on confirm the core verifies the certificate and
  commits Add + Welcome.

## 5. Invariant + docs

- [ ] 5.1 `openspec/config.yaml` context: edit the commit-authority invariant — remove
  "server-issued inactivity Removes"; the committable server Removes are revoked-leaf
  only. `docs/architecture-decisions.md`: same edit, with the small-group collapse as
  the rationale and a Mermaid of the three-concept split (design D1).

## 6. Tests

- [ ] 6.1 `server/tests/liveness_membership.rs`: 1.1 and 1.2 now green; a revoked
  device is still removed from every group (unchanged `Revoked devices leave every
  group`); a full-queue device is undeliverable but still a member.
- [ ] 6.2 `client/tests/manual_readd.rs`: a stuck device's `RequestReadd` raises a
  prompt and commits nothing until the admin/peer confirms; on confirm the device
  rejoins and a held message goes to accepted. Red without section 3/4.
- [ ] 6.3 `cargo test --workspace --locked` green; `cargo fmt --all --check` and
  `cargo clippy --workspace --all-targets --locked -- -D warnings` clean.
- [ ] 6.4 `openspec validate membership-liveness-split --strict` passes.

## 7. After the deploy (owner / tracker)

- [ ] 7.1 On the real server: the collapsed named groups do NOT re-collapse; an
  offline member stays a member; the admin sees an "undeliverable, re-add?" prompt and
  the group is restored only on the admin's tap. (Any repair of an already-collapsed
  group is separate owner-approved remediation, not this change.)
