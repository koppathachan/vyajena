# Design — commit-log-retention

## D1. Keep commit rows for undeliverable devices

`delete_all_deliveries` currently runs `DELETE FROM deliveries WHERE device_id = ?1` —
every kind. Scope it to `APPLICATION`, mirroring `log::expire`, which already filters
`WHERE e.kind = APPLICATION`. Commit-log rows (`COMMIT` / `PROPOSAL` / `WELCOME`) stay, so
the group keeps the commit chain the absent device needs. This is what
`message-delivery: Commit log` ("Commit kept for an offline member") already requires; the
change only makes the undeliverable path stop violating it.

Consequence: a commit is GC'd group-wide only once every member (including the absent one)
acks it, or the TTL (D2) fires. One absent device therefore pins the group's commit log
until it returns or times out.

## D2. Explicit retention bound: `commit_log_ttl`

`membership-liveness-split` removed the implicit bound (inactivity removal eventually
dropped the device and its commits). Replace it with an explicit TTL on commit-log entries:
kept until all acks OR `commit_log_ttl` after `accepted_at`, whichever first. A sweep drops
expired commit-log delivery rows (and GC's the envelope when no row remains), exactly like
the application `expire` path but with its own, longer cutoff.

Dropping a device's commit rows past the TTL does **not** change membership — the leaf
stays (`Liveness never shrinks a group`). The device simply becomes wedge-eligible and
falls back to `Manual re-add by explicit action`. So the wedge goes from routine (any swept
device) to rare (only devices absent longer than the TTL).

Default 30 days, `>= queue_entry_ttl` (7 days) so a device is never behind on commits while
still within its application window.

## D3. Storage cost (why keeping commits is cheap)

Envelope stored once, shared by all devices; a kept delivery row (~30 bytes) just pins it
from GC. Commit envelope ~1–5 KB (MLS path update, grows ~log(group size)).

Commits are dominated by the 7-day leaf rotation: ~one per device per group per week.

| Group | ~commits/week | 30-day pin per absent device |
|---|---|---|
| Small named (~5 devices) | ~5 | ~40–80 KB |
| Lobby (~20 devices) | ~20 | ~250 KB |

Sub-megabyte per absent device on a single-board Linux host with GBs free — negligible. This is why
the TTL can be generous.

## D4. Interaction with other changes

- `membership-liveness-split`: complementary. A returning inactive device now catches up
  via its kept commits instead of wedging, so the manual re-add prompt that change adds
  becomes a rare fallback (long-absent devices + genuine key changes), not the normal path.
  Reinforces the client "don't stall/wedge an intact inactive member" behaviour.
- Manual re-add is still required for re-keyed leaves (cert fails verification) and for
  devices past `commit_log_ttl`, so that change is not made redundant.
- `roster-of-record`: unaffected; the re-add prompt path remains.
- Key rotation (`OWN_LEAF_MAX_AGE` = 7 days) is the main commit source but is a
  post-compromise-security knob, not a storage lever. Left unchanged here; shortening it
  increases commits and storage, lengthening it weakens PCS — owner's call, out of scope.
