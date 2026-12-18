## Why

After server 0.11.0 reached the real server (2026-12-18), the owner's phone got a
burst of "re-add" prompts, and gets them again on every reconnect. #141
(`membership-liveness-split`) made the server re-send, on every connect of an admin
device, a `RejoinNotice` for each undeliverable member and for each pending server
Remove, and the roster reconciler (`roster-of-record`) re-sends its drift prompts to
admin devices on every 60-second sweep. Nothing remembers that a device was already
prompted, so a prompt the admin does not act on comes back forever. The real server
held 19 pending Removes (mostly left over from the old inactivity path) and 5
undeliverable devices, so the owner saw them all at once.

It was not caught because every test starts a fresh server, connects once and checks
that the prompt arrives; none reconnects or waits across sweeps. And the real server
jumped from 0.9.0 (schema 14) to 0.11.0 (schema 25) in one deploy, so #141 met real
backlog data for the first time in production.

## What Changes

- **Server:** a ledger `advisory_prompts` records, per prompted device, group, target
  and kind, the group epoch at which the prompt was last sent. Connect-time and sweep
  prompts are sent only when no record exists for the current epoch.
- **Server:** a target's new `RequestReadd` (outcome asked) clears its records for that
  group, so a fresh ask reaches an offline confirmer again.
- **Server:** the sweep's roster-drift prompts go only to connected devices, so a record
  means the prompt was delivered.
- **Server:** migration `0028_drop_leftover_inactivity_removes.sql` drops the pending
  Removes of non-revoked devices left by the old inactivity path, which read as re-add
  asks (the root cause of the 0.11.0 prompts).
- One-shot live prompts (a device just marked undeliverable, a device's own ask) are
  unchanged.

## Capabilities

### Modified Capabilities
- `group-membership`: new requirements "Advisory prompts are not repeated" and "Leftover
  inactivity Removes are not re-add asks"; "Re-add into
  a DM or named group" no longer repeats on every connect.

## Impact

Server only: migrations `0027_advisory_prompts.sql` and
`0028_drop_leftover_inactivity_removes.sql`, `membership/prompts.rs`,
`messaging/stream.rs`, `messaging/write.rs`, `messaging/sweep.rs`, `keys/mod.rs`. No
proto, core or app change.
