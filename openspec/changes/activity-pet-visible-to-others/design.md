## Context

`activity-pet-health` establishes: pet identity (species, name, birth, death) in the
`Profile`; the live animation derived on-device from a leaky-bucket volume signal and
the inactivity clock; death and re-pick. It keeps the live state local and does not
show a member's pet to anyone else. This change adds the social layer.

The only channel to other members is the encrypted `Profile` body, which already
reaches everyone and is cheap when sent rarely. The live animation must stay local
(it changes constantly); what others get is a coarse, slow-moving summary.

## Goals / Non-Goals

**Goals:**
- Let members see each other's pets at a glance in Contacts and the chat list.
- Keep the wire cost low and the shared signal coarse (a band, not a feed).

**Non-Goals:**
- Streaming someone else's live animation.
- Per-contact hiding / privacy toggles (possible later).
- Any server role: the coarse state rides the existing encrypted `Profile`.

## Decisions

### D0: One pet health per user (owner, 2026-12-17)

Today each device feeds its leaky bucket only from its own sends and clocks danger
from its own last connect, so a user's phone and tablet can show different health,
and a new device starts empty. Broadcasting that would make others see whichever
device spoke last. So health becomes per user: a device feeds its bucket on the
user's sends from **any** of their devices (own-device fan-out already delivers
them) and resets its danger clock on any message it receives from another own
device. Identity (species, name, birth, death) already follows the user to every
device through the `Profile` re-send after an Add (`activity-pet`: One pet on
every device), so nothing new is needed for a newly joined device beyond this.
Only the device that sees the band change sends; with D0 the devices agree, so at
worst two devices send the same band once each.

### D1: A coarse state, not the live animation

The seven live animations collapse to a small enum for broadcast:

| Live | Coarse |
| --- | --- |
| Idle, Happy, Sleeping | `Healthy` |
| Hungry | `Hungry` |
| Weak, Critical | `Weak` |
| Overfed | `Overfed` |
| (dead) | `Dead` |

Others render the species sprite in a resting frame plus a tint/badge for the coarse
state. They never see the exact animation, the fullness value, idle days, or counts.

### D2: Rate-limited re-send on band change

A member re-sends their `Profile` carrying the coarse state only when the coarse
state **changes band**, and at most once per `PET_STATE_MIN_RESEND` (proposed
`1h`). So the common case — a healthy pet bobbing between Idle/Happy/Sleeping — sends
**nothing** (all map to `Healthy`). Transitions are few: Healthy↔Hungry↔Weak,
Overfed, Dead. This bounds traffic to a handful of `Profile` messages per member per
day at worst.

```mermaid
flowchart LR
  live[live PetAnimation] --> coarse[coarse state D1]
  coarse -->|band changed AND<br/>≥ min interval| profile[Profile re-send]
  profile --> members[other members]
  members --> contacts[Contacts rows]
  members --> chats[chat-list rows]
```

### D3: Where others' pets appear

- **Contacts tab:** each member row gains a small pet indicator (species + coarse
  tint).
- **Chat list:** each row (the group, each DM) shows the counterpart's pet indicator.
- **Member profile view:** the pet shown larger, resting frame, with the coarse
  state; no live animation for others.

A member with no pet yet, or whose client predates this change, simply shows no
indicator.

## Risks / Trade-offs

- **Reveals each member's coarse activity band to the group.** → Intended and
  documented; kept coarse (a band, never counts/timestamps). A per-contact hide
  toggle can be added later if wanted.
- **Extra `Profile` traffic.** → Bounded by D2 (band-change + min interval); the
  healthy steady state sends nothing.
- **Stale coarse state** if a member goes offline mid-band. → Acceptable; others see
  the last broadcast until the member returns, and `Dead`/inactivity resolves it.

## Open Questions

Resolved by the owner on 2026-12-17: the five-state enum and
`PET_STATE_MIN_RESEND = 1h` as drafted; no hide toggle in this change (a later
toggle stays possible).
