## 1. Reproduce

- [x] 1.1 `client/tests/reinvite_dms.rs::a_re_invited_user_rejoins_the_dm_they_were_in`:
  red on the unchanged server (the new device refuses the DM Welcome: "a certificate
  for bob@chat does not verify against the pinned identity key").

## 2. Server: revoked leaves are removed

- [x] 2.1 `inactivity::needing_proposal` also returns revoked devices still in the
  group's tree, so `reissue_removes` (after each commit) and the sweep cover them.
- [x] 2.2 `messaging::propose_removes_of_revoked`: the server's Remove of a revoked
  device's leaf in every open group it is in, without marking it inactive.
- [x] 2.3 `Devices.Register`: on a re-key, call 2.2 for each revoked device in the
  registering transaction and wake the members that got a proposal.

## 3. Server: the DM announcement waits for the old leaf

- [x] 3.1 `joins::dm_needing` leaves out a device while a revoked device of its user
  has a leaf in the DM.
- [x] 3.2 An accepted commit that removes a leaf from a DM sends the notices the DM
  then owes.

## 4. Tests

- [x] 4.1 `server/tests/revoked_leaves.rs`: the re-key issues the Remove in the lobby
  and the DM at once; the sweep issues one a revoked leaf never got (a pre-change
  database); the Remove is reissued in each new epoch; the new device is announced to
  the DM only after the old leaf left. All four red without section 2/3.
- [x] 4.2 `client/tests/reinvite_dms.rs`: the re-invited user rejoins the DM and both
  sides send; a DM peer offline during the re-invite heals the DM when it returns.
  Both red without section 2/3.
- [x] 4.3 `cargo test --workspace --locked` green; `cargo fmt --all --check` and
  `cargo clippy --workspace --all-targets --locked -- -D warnings` clean.

## 5. Spec

- [x] 5.1 `openspec validate evict-revoked-leaves --strict` passes.

## 6. After the deploy (owner / tracker)

- [ ] 6.1 On the real server: the sweep issues the Remove of the revoked leaf in the
  two affected DMs; the peers' devices commit it; the re-keyed user's phone is
  re-added on its next start and can send.
