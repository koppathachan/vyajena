## Why

A single accepted `COMMIT` that both keeps a device as a member and re-adds it — a
same-device re-add, where the device's old leaf is Removed and a fresh leaf Added in
one commit — makes the server queue that device **two** deliveries for the one commit:
once as a recipient (the bare commit) and once as an added device (its Welcome), both
at the same `server_seq`. The `deliveries` table's primary key `(device_id,
server_seq)` rejects the second insert, so the whole accept transaction rolls back with
`UNIQUE constraint failed: deliveries.device_id, deliveries.server_seq`, the committer's
`Connect` stream is torn down, and — because the commit never commits, its `msg_id` is
never deduped — the client resends it on every reconnect. The result is a ~1 Hz
connect→error→reconnect loop on the committing device that also blocks its sends.

This is latent, pre-existing fan-out code, newly triggered by `dm-welcome-recovery`: a
DM re-add deliberately does **not** mark the stuck device inactive, so it stays in
`active_members` (the recipient set) while also being the added device — the exact
overlap. It was observed in production on the admin's device after the 0.8.2 rollout
(323 `UNIQUE` errors, 1:1 with the device's stream reopens) and reproduced live on the
device. Full diagnosis: session note `admin-flap-crash-investigation-2026-11-29.md`.

The existing `message-delivery` **Commit log** requirement already says a commit's
Welcome is delivered to its recipients "in place of the commit" — the fan-out simply
fails to honour that for a device that is in both sets.

## What Changes

- **Server fan-out** (`server/src/messaging/write.rs`): in the `COMMIT` recipients
  loop, skip any device that is in `accepted.added`. An added device receives the
  Welcome (queued by the added loop), never also the bare commit, so each device gets
  exactly one delivery for the commit. No other behaviour changes.
- **Spec**: clarify the Commit log requirement — a device the commit both keeps and
  re-adds gets exactly one entry, its Welcome.
- **Test**: a deterministic server test submits one commit that Removes+Adds the same
  still-active DM member and asserts the device gets exactly one delivery (its Welcome)
  and the write succeeds (red before the fix: the duplicate insert fails the write).

No proto, client, app, or DB-schema change. No version bump (the release is a separate
step). Needs a server deploy to take effect in production.

## Impact

- Affected spec: `message-delivery` (Commit log).
- Affected code: `server/src/messaging/write.rs`; test support `server/tests/support/clients.rs`; test `server/tests/dm_readd.rs`.
- Fixes the admin-device connect/disconnect loop and failed sends once deployed.
