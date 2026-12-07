# Tasks

## 1. Proto (proto-first)
- [x] 1.1 Add `bytes group_id = 5;` to `RequestReaddRequest` in
  `proto/vyajena/v1/keys.proto` (empty = the lobby/system group). Document it.
- [x] 1.2 `cargo run -p pbgen`; commit the regenerated `server/src/pb.rs`,
  `server/tests/support/pb.rs`, `client/src/pb.rs`.

## 2. Server (group-scoped re-add)
- [x] 2.1 `server/src/membership/readd.rs`: `is_member(conn, device, group_id)` checks
  that group's tree (not `kind='system'`). Keep `welcome_queued` as is (device-scoped).
- [x] 2.2 `server/src/messaging` `can_readd`: for a DM, allow either member (helper is an
  active member of that DM other than the stuck device); keep the own-user/admin rule for
  the lobby and named groups. Thread the group kind / peer in.
- [x] 2.3 `server/src/keys/mod.rs` `request_readd`: resolve the target group from
  `request.group_id` (empty → the system group via `group_row`); run `is_member`,
  `mark_inactive`, `active_members`, `can_readd` and `rejoin_notice` against it.
- [x] 2.4 Confirm `inactivity::mark_returned`/`set_proposed` and the sweep already handle a
  DM `group_id` (they are group-keyed); adjust `mark_inactive` if it assumes the main group.

## 3. Client (scan + authority + group-scoped Readd)
- [x] 3.1 `client/src/engine/jobs.rs` `request_readd`: send `group_id` on the
  `RequestReaddRequest`; carry the group through `Job::RequestReadd`.
- [x] 3.2 Scan (engine, when idle): for each DM/named group with a chat row but
  `mls::group::load` == None while the device is a server member, push a group-scoped
  `RequestReadd`, once per start / per refused Welcome, under the daily limit. Do not fire
  for a DM that holds the group and only lacks the peer.
- [x] 3.3 `refuse_welcome` already fires per group — pass its `group_id` through to
  `RequestReadd`.
- [x] 3.4 `on_rejoin_notice`: use `notice.group_id`; for a DM allow the peer (not only
  own-user/admin) and compute `seen` from the DM group (`self.dms.get(group_id)`), not
  `self.group`.
- [x] 3.5 `on_rejoin_notice` routes a DM/named-group rejoin to the existing `Job::AddToDm`
  (which already stages the server's pending Remove of the old leaf + the fresh Add +
  Welcome), instead of a DM variant of `Job::Readd`; `Job::Readd` stays the lobby path.

## 4. Tests
- [x] 4.1 server test: stuck DM member asks with its `group_id` → `Asked`; non-member →
  `NotAMember`; the peer (not admin) gets the DM rejoin notice; daily limit still bounds it.
  `// spec: group-membership/re-add-into-a-dm-or-named-group`.
- [ ] 4.2 client/bridge test: a device that could not use its DM Welcome is re-added by the
  peer with no user action and a held message reaches accepted; a DM only waiting for the
  peer does not self re-add.
- [ ] 4.3 `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`,
  `cargo test` green; `cd app && flutter analyze` + `flutter test` green (if any Dart touched).

## 5. Validate
- [x] 5.1 `openspec validate dm-welcome-recovery --strict` passes.
