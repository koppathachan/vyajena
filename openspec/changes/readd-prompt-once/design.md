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

**D5. The pending-Remove list is not narrowed here.** `awaiting_readd` still treats every
pending server Remove as an ask, including rows left over from the old inactivity path.
With D1 they prompt once per epoch, not per connect. Narrowing them to explicit asks
needs a persistent ask record and is left to a follow-up.
