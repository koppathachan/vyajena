## Why

`activity-pet-health` keeps each member's pet on their own Profile tab. The social
point of a pet is that others see it — a friend glancing at their contacts can tell
your canary is starving and nudge you. This change makes a member's pet visible to
other members, which `activity-pet-health` deliberately deferred (its OQ-B).

## What Changes

- **A coarse, low-rate pet signal rides the `Profile`.** On top of the species, name
  and death already synced by `activity-pet-health`, a member broadcasts a *coarse*
  pet state — `Healthy`, `Hungry`, `Weak`, `Overfed`, or `Dead` — not the live
  animation. It is **rate-limited**: a member re-sends their `Profile` only when the
  coarse state crosses a band boundary, and no more than once per a fixed minimum
  interval, so a chatty user does not flood the group.
- **Others' pets show in Contacts and the chat list.** A small pet avatar/indicator
  appears next to each member in the Contacts tab and on chat-list rows, drawn from
  that member's coarse state (species sprite + a health tint/badge). Tapping through
  to a member's profile shows their pet larger.
- **Privacy is explicit.** Revealing your coarse activity band to the group is the
  cost of the feature; it is documented, and the signal is coarse (a band, never
  message counts or timestamps).

Out of scope: the live frame-by-frame animation of someone else's pet (others see a
coarse state, refreshed occasionally, not a running animation); per-contact hiding
of your pet (could be a later toggle).

## Capabilities

### New Capabilities

- (none)

### Modified Capabilities

- `message-content`: `Profile` gains a coarse pet-state field, with the rate-limit
  rule for re-sending it.
- `activity-pet`: the mapping from the live state to the coarse broadcast state,
  and pet health per user instead of per device (design D0).
- `app-ui`: other members' pets shown in Contacts, on chat-list rows, and in the
  member profile view.

## Impact

- **Depends on `activity-pet-health`** (pet identity + live state must exist first).
- `.proto`: `proto/vyajena/v1/content.proto` (`Profile` coarse-state field; additive,
  optional). `PROTOCOL_VERSION`: unchanged. Regenerate `pb.rs`.
- Code: `client/src/pet/` and `client/src/store/pet.rs` (user-wide feeding,
  coarse state, re-send gating), the profile send path,
  `bridge/src/api/`, `app/lib/members/` (contacts), `app/lib/chat/` (list rows), `app/lib/pet/`, member
  profile view.
- Privacy: a member's coarse activity band becomes visible to the group. No message
  content, counts or timestamps are shared.
