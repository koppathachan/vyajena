## Why

A returning device can wedge: it holds a group but is behind the epoch, and the one
commit that would move it forward is gone from the server, so it can never catch up
and must be manually re-added. This is avoidable.

Two facts collide:

- **The spec already promises commits are kept for offline members.** `message-delivery:
  Commit log` says `COMMIT`, `PROPOSAL` and `WELCOME` entries are exempt from expiry and
  the queue cap and are deleted only once every device that must receive them has
  acknowledged them ("Commit kept for an offline member"). The implementation violates
  this: marking a device undeliverable deletes **all** its delivery rows
  (`delete_all_deliveries`), commit rows included, so the group GC's commits the absent
  device still needs. That is the wedge.
- **`membership-liveness-split` removed the only bound on commit-log growth.** The old
  `Expiry and gap notice` text ended "Devices that stay offline are handled by inactivity
  removal before this applies" — inactivity removal eventually dropped a long-absent
  device and GC'd its commits. That change makes inactivity **never** remove a device, so
  nothing now bounds how long commits are pinned for a device that never returns.

So honoring `Commit log` (keep commit rows for undeliverable devices) fixes the wedge for
the common case, but needs an explicit replacement bound so a permanently-dead device
cannot pin the group's commit log forever.

## What Changes

Stacks on and lands after `membership-liveness-split`.

- **Undeliverable drops only application entries** (`message-delivery: Per-device queues`,
  modified). Marking a device undeliverable SHALL drop its queued `APPLICATION` entries
  and stop queueing new ones, but SHALL keep its `COMMIT` / `PROPOSAL` / `WELCOME` commit-
  log entries, exactly as `Commit log` already requires. A device back within the window
  then catches up with no wedge and no re-add.
- **Commit log has an explicit retention bound** (`message-delivery: Commit log`,
  modified). Commit-log entries SHALL be kept until every device that must receive them
  acknowledges, or until a configurable `commit_log_ttl` after `accepted_at`, whichever
  comes first. Past that the server SHALL drop the lagging device's commit-log entries —
  **without** changing its membership (`group-membership: Liveness never shrinks a group`).
  A device behind dropped commits falls back to manual re-add
  (`group-membership: Manual re-add by explicit action`).
- **Stale backstop wording fixed** (`message-delivery: Expiry and gap notice`, modified).
  Drop the "handled by inactivity removal" sentence; inactivity no longer removes.
- **New configurable limit** (`server-runtime: Configuration`, modified). `commit_log_ttl`
  (default 30 days, SHALL be `>= queue_entry_ttl`), logged at startup like the other
  limits.

## Open decisions (owner)

- `commit_log_ttl` default. Drafted 30 days (storage cost of keeping commits that long is
  sub-megabyte per absent device for our group sizes — see design D3). Longer makes the
  wedge rarer at negligible cost; shorter falls back to manual re-add sooner.
- Whether key-rotation cadence changes. Not in this change: `OWN_LEAF_MAX_AGE` stays 7
  days. Flagged only because rotation is the main commit source; see design D4.

## Proto

- No `.proto` change. This is server retention policy plus one config field. No
  `PROTOCOL_VERSION` bump, no `pbgen`.

## Impact

- Affected specs: `message-delivery` (Per-device queues; Commit log; Expiry and gap
  notice), `server-runtime` (Configuration).
- Affected code: `server/src/messaging/log.rs` (`delete_all_deliveries` → application-only;
  a new TTL sweep for commit-log entries), `server/src/messaging/write.rs`
  (`mark_undeliverable`), `server/src/messaging/sweep.rs` (run the commit-log TTL),
  `server/src/runtime/config.rs` (`commit_log_ttl` on `Limits`). No client change; no
  DB-schema change (uses existing `envelopes.accepted_at` + `kind`).
- Needs a server deploy. No app release.
- Depends on `membership-liveness-split` (modifies requirements that change also touches;
  rebase its post-change text).
