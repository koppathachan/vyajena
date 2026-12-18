## Context

Three server paths raise advisory re-add/remove prompts to admin (or DM peer) devices:
1. connect: every undeliverable member of the lobby/named groups (`inactivity::undeliverable`);
2. connect: every device with a pending server Remove (`inactivity::awaiting_readd`);
3. sweep (60 s): roster drift (`write::reconcile_prompts`).
All three repeat with no memory of what was sent.

## Decisions

**D1. Dedupe per (prompted device, group, target, kind), keyed by group epoch.** A
prompt is "new" when the group's epoch moved since it was last sent to that device.
An epoch change is the cheapest signal that membership changed, so the prompt may mean
something new. Rejected: once forever (a re-drift after a fix would never prompt
again); client-side dedupe (every core and app version would need it, and the server
would keep sending).

**D2. A new ask clears the record.** `RequestReadd` with outcome asked is a real event
from the stuck device, so it may prompt an offline confirmer again even in the same
epoch.

**D3. Sweep drift prompts only to connected devices.** The hub drops frames for an
offline device, so recording a prompt that was never delivered would lose it. Offline
devices get it at the first sweep after they connect.

**D4. Live one-shot prompts are not recorded.** A device just marked undeliverable,
or one asking now, is a single event. Recording it from a live send could suppress the
connect-time copy for a device whose stream was down. At most one duplicate (live, then
the next connect) is acceptable.

**D5. Leftover inactivity Removes are dropped (migration 0028).** Prod after the
0.9.0 → 0.11.0 jump held 19 pending Removes of 13 non-revoked devices, all from the old
inactivity path: their leaves never left the tree, most still send at the current lobby
epoch, and none had asked. `awaiting_readd` read every such row as an ask, so D1 alone
would still prompt for them at each lobby epoch (about three a day). Since
liveness-split the server writes a pending Remove of a non-revoked device only for a
DM or named-group ask (lobby asks write none), and an asking device asks again at its
next start, so dropping all of them loses no real ask. Rejected: an `asked` column on
`pi_removes` (a schema change for a one-time cleanup). Clients may still hold those
Remove proposals in DMs whose epoch has not moved; that is out of scope here.
