## 0. Before starting

- [x] 0.1 Owner approves the new requirements and the `commit_log_ttl` default (30 days).
  Confirm this lands AFTER `membership-liveness-split` and rebases onto its post-change
  text for `message-delivery: Per-device queues`.

## 1. Server: keep commit rows for undeliverable devices

- [x] 1.1 `server/tests/server/commit_retention.rs::undeliverable_keeps_the_commit_chain`:
  red on today's server — a device marked undeliverable with un-acked commits still has
  those commit-log deliveries afterward, and only its `APPLICATION` deliveries are gone.
- [x] 1.2 Scope `log::delete_all_deliveries` to `Kind::Application` (mirror `log::expire`),
  so `mark_undeliverable` keeps `COMMIT` / `PROPOSAL` / `WELCOME` rows. 1.1 green.
- [x] 1.3 `commit_retention.rs::returning_device_catches_up_without_a_readd`: a device
  offline past the inactivity sweep but back within `commit_log_ttl` catches up from its
  kept commits and emits no re-add request and no out-of-sync.

## 2. Server: explicit commit-log retention bound

- [x] 2.1 `server/src/runtime/config.rs`: add `commit_log_ttl` to `Limits` (default 30
  days); refuse to start if `commit_log_ttl < queue_entry_ttl`, naming the field.
- [x] 2.2 `log::expire_commit_log(conn, cutoff)`: delete commit-log deliveries older than
  `commit_log_ttl` (by `accepted_at`) and GC envelopes no device still needs; do NOT touch
  membership. Run it in the sweep.
- [x] 2.3 `commit_retention.rs::commit_dropped_past_the_ttl`: a device that never acks a
  commit loses that delivery at `commit_log_ttl`, stays a member (no `pi_removes` row), and
  the envelope is GC'd once no device needs it.
- [x] 2.4 `commit_retention.rs::commit_log_ttl_must_exceed_queue_entry_ttl`: a config with
  a too-short `commit_log_ttl` is refused at startup, naming the field.

## 3. Config + docs

- [x] 3.1 `server/src/runtime/config.rs` doc block and `server/local.toml` /
  `deploy/server/config.toml` template: document `commit_log_ttl` with the default and the
  `>= queue_entry_ttl` rule; log it in the effective-config line.
- [x] 3.2 `docs/architecture-decisions.md`: note that inactivity no longer bounds commit-log
  growth and `commit_log_ttl` is the explicit bound; a returning device within it catches
  up, past it falls back to manual re-add.

## 4. Gates

- [x] 4.1 `cargo test --workspace --locked` green; `cargo fmt --all --check` and
  `cargo clippy --workspace --all-targets --locked -- -D warnings` clean.
- [x] 4.2 `openspec validate commit-log-retention --strict` passes; tasks ticked.
