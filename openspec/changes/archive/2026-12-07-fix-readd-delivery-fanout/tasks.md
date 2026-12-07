## 1. Fix the commit delivery fan-out

- [x] 1.1 In `server/src/messaging/write.rs`, in the `Kind::Commit` recipients loop,
  skip any `recipient` whose `device_id` is in `accepted.added` (the added devices get
  the Welcome instead), so each device gets exactly one delivery for the commit.

## 2. Test

- [x] 2.1 Add test-support helpers in `server/tests/support/clients.rs`:
  `commit_add_consuming_proposals` (and `receive_proposal`, already present) to build a
  single Remove+Add commit as a DM peer re-adds.
- [x] 2.2 Add `server/tests/dm_readd.rs::a_same_device_re_add_queues_one_delivery_not_two`:
  the server issues its external Remove, the peer commits it together with a fresh Add of
  the same still-active DM member; assert the device receives exactly one delivery (its
  Welcome) and the write succeeds. Red before 1.1 (the duplicate insert tears down the
  committer's stream), green after.
- [x] 2.3 `cargo test -p server` green; `cargo fmt --all --check` and
  `cargo clippy --workspace --all-targets --locked -- -D warnings` clean.

## 3. Spec

- [x] 3.1 `openspec validate fix-readd-delivery-fanout --strict` passes.
