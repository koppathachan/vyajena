# Tasks: readd-prompt-once

Owner asked for it directly (2026-12-18), after the 0.11.0 deploy flooded the
owner's phone with re-add prompts.

## 1. Server
- [x] 1.1 Migration `0027_advisory_prompts.sql`: table `advisory_prompts` (prompted
  device, group, target, kind, epoch).
- [x] 1.2 `membership/prompts.rs`: `first_this_epoch` (check and record) and
  `clear_target` (one group).
- [x] 1.3 `messaging/stream.rs`: filter both connect-time prompt loops through the ledger.
- [x] 1.4 `messaging/write.rs` and `sweep.rs`: drift prompts only to connected devices,
  filtered through the ledger.
- [x] 1.5 `keys/mod.rs`: an asked `RequestReadd` clears the target's records in that group.
- [x] 1.6 Tests:
  - `// spec: group-membership/advisory-prompts-are-not-repeated`
  - `// spec: group-membership/re-add-into-a-dm-or-named-group`
- [x] 1.7 Migration `0028_drop_leftover_inactivity_removes.sql`: drop pending Removes of
  non-revoked devices; test
  `// spec: group-membership/leftover-inactivity-removes-are-not-re-add-asks`.
