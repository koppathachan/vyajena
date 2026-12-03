## Context

`activity-pet-sprites` (PR #98, not yet archived) landed the pet art, the core
`pet_sprite` path and a manual picker, leaving the behaviour as open questions.
This change adds the behaviour. The relevant architecture:

- The server already enforces inactivity: `presence.last_seen_at` is bumped on
  every stream connect, and a 60s sweep marks a device inactive after
  `INACTIVITY_TIMEOUT` (7 days), issuing the external Remove
  (`server/src/membership/inactivity.rs`, `messaging/sweep.rs`). The message queue
  is bounded the same way: `QUEUE_ENTRY_TTL` 7 days and `QUEUE_CAP` 1000 entries.
- A removed device learns it was removed (RemovedNotice) and returns through
  Automatic re-add. So "death by inactivity" and "coming back" already exist as
  server behaviour; the pet only reflects them.
- User-owned state syncs only inside encrypted messages, via the `Profile` body of
  `Content` (`proto/vyajena/v1/content.proto`). The server sees ciphertext only.

## Goals / Non-Goals

**Goals:**
- One pet per user, picked once and named, consistent across the user's devices.
- A pet whose state reflects *healthy* activity — penalising both silence (a
  security concern) and flooding — from cheap, low-storage signals.
- Reuse the existing inactivity machinery for death and recovery; add no server role.

**Non-Goals:**
- Others seeing your pet in their contacts/chats (separate change).
- A server-side human-engagement timestamp distinct from device connect (only
  needed if background message pull is added; see Open Questions).
- Perfect cross-device agreement of the *live mood* frame-by-frame (identity and
  death sync; mood is derived locally — see D3).

## Decisions

### D1: Identity in the `Profile`, live state derived locally

Pet **identity** (species, name, birth time, death marker+cause) is added to the
`Profile` body — optional fields, so older clients ignore them. Picking, renaming
(only at birth) and death each send one `Profile`, which reaches all the user's
devices (and, harmlessly, other members, who do not display it yet). These are
rare events, so the wire cost is negligible.

The pet's **live animation** is derived on-device and never sent, because it
changes constantly and must not flood the group or leak a live activity feed.

```mermaid
flowchart LR
  send[user sends message] --> bucket[leaky bucket<br/>fullness 0..1]
  conn[last connect] --> idle[idle age vs 7-day clock]
  bucket --> state[derive PetAnimation]
  idle --> state
  state --> card[Profile Pet card]
  pick[pick / rename / death] --> profile[Profile body]
  profile --> devices[user's other devices]
```

*Alternatives:* sending live state as app messages (rejected — traffic + it is the
others-visible feature, deferred); on-device only with no `Profile` sync (rejected
— breaks "one pet per user across devices", point 5).

### D2: The leaky bucket (volume → mood)

State is two numbers: `fullness` (0..1) and `updated_at`. On each sent message:
`fullness = clamp(fullness - drain_rate * elapsed + fill_step, 0, 1)`. Reading the
state at any time applies the drain for the elapsed interval first. This is the
"counting cards with a cap" the owner described, made to decay: bursts raise it,
quiet lowers it. One `f32` + one timestamp per user, kept in the core's store.

*Why leaky bucket over the alternatives:* a plain saturating counter never falls
without an explicit idle subtraction; an EWMA has no clean hard cap; a sliding
window needs N buckets. The leaky bucket gives decay **and** a cap in one scalar.

**Locked defaults** (owner-approved 2026-12-03; constants live in `protocol/`,
tunable later):

- `fill_step = 0.08` per sent message (≈ 13 messages fills empty → full in a burst).
- `drain_rate = 1.0 / 24h` (full drains to empty over a quiet day; a steady few
  messages a day holds the healthy band).
- `overfed` threshold `= 0.85`; healthy band `0.15 .. 0.85`; `fullness < 0.15`
  reads as hungry on the volume axis.
- `overfeed_limit`: `fullness` held `≥ 0.95` continuously for `48h` → overfeed death
  (track `overfed_since`).

### D3: State mapping, danger first

Danger (safety) overrides mood:

| Condition (checked top-down) | `PetAnimation` |
| --- | --- |
| idle age ≥ 6 days (removal imminent) | `Critical` |
| idle age ≥ 4 days | `Weak` |
| idle age ≥ 2 days, or `fullness` < 0.15 | `Hungry` |
| `fullness` ≥ 0.85 | `Overfed` |
| healthy band, app active, recently fed | `Happy` |
| healthy band, app backgrounded / quiet | `Sleeping` |
| healthy band, otherwise | `Idle` |

Death (dead marker in the profile) paints nothing — the card shows the death and
the re-pick control. Idle-age cutoffs are the locked defaults above.

### D4: Death and recovery reuse inactivity

- *Inactivity death*: the device already observes its removal (RemovedNotice) and
  the 7-day clock; the client marks the pet dead (cause = hunger) and, on
  Automatic re-add, shows the pick-a-pet screen. The server is unchanged.
- *Overfeed death*: detected on-device when `fullness` holds the cap past
  `overfeed_limit`; the client writes the death marker to the `Profile` (so all the
  user's devices agree) and shows the notification and re-pick. No removal.

### D5: Canary art reuses the sprite pipeline

The attached `canary-pet-sprites.zip` is already in the sprite format (a
`canary.py` composer, 16 frames = idle 4 + six states 2, `canary.txt`/`.bin`,
baseline on row 30). It drops in as `PetSpecies::Canary` with
`client/assets/pet/canary.{txt,bin}` and `tools/pet-art/canary.py`; `check.py`
must pass on it. No structural change.

### D6: Profile merge semantics (apply-time finding, owner-approved 2026-12-03)

The store replaces `display_name`/`about` wholesale on every `Profile`, and an
older client re-encoding a `Profile` drops fields it does not know. Applied naively
the pet would be wiped by an old device's display-name edit. So pet fields **merge**:
absent fields leave the stored identity alone; death is the marker, never absence;
a carried identity replaces the stored one only when newer (later `born_at`, or the
same `born_at` plus a death marker the stored one lacks); alive = no `died_at` or
`born_at > died_at`. A device sending any `Profile` includes its user's current pet.
Spec: `message-content/pet-identity-merges-never-replaces`.

### D7: Choosing among Idle, Happy and Sleeping (owner-approved)

D3 left "app active, recently fed" open. The bridge takes an `app_active` flag.
`Happy` = app active and a message sent within the last 1 hour; `Sleeping` = app
not active; otherwise `Idle`. Constant `HAPPY_WINDOW` in `protocol/`.

### D8: Starting fullness (owner-approved)

A new bucket starts at `fullness = 0.5` (the middle of the healthy band), at birth
and for upgrading members, so a new pet is not born `Hungry`. Constant
`INITIAL_FULLNESS` in `protocol/`.

### D9: Idle age from a per-device last-connect time (owner-approved)

The core stores a per-device `last_connect_at`, bumped on each successful stream
connect (the same event that bumps the server's `presence.last_seen_at`), and
derives the danger level from `now - last_connect_at` against the cutoffs in D3.
The inactivity-death trigger is `Event::RemovedForInactivity` for the **main group
only** (a DM's stalled notice does not kill the pet); the death marker (cause =
hunger) is written to the `Profile` once the device is back in the group, and is
idempotent across the user's devices because identity merge (D6) ignores a repeat.

### D10: Nudges (owner-approved)

Notifications default off, stored per device in the core. While the app runs, a
transition into `Hungry`/`Weak`/`Critical`/`Overfed`/death raises one local
notification; on foreground the app also schedules an OS local notification for the
2-day idle mark, cancelled and rescheduled on every foreground, using the existing
local-notification plumbing (no new plugin, no server push).

### D11: App wiring (apply-time decisions)

- A `PetModel` (polls the core's `pet_state` every 30s while in front and on
  resume) sits above the home shell; a `PetGate` puts the pick screen over the app.
  With **no pet** it blocks. After a **death** it shows the death and the choice
  but offers "Later", so a dead pet never locks the user out of their chats; the
  Pet card then shows the death and a "Choose a new pet" control.
- The bridge returns one `PetView` (status, species, name, animation, fullness,
  death cause); the app holds no pet logic.
- **Nudges needed new native plumbing.** The existing local-notification path was
  Android-only and immediate (`showNotifications`); iOS had no local post and
  nothing could be scheduled. So `vyajena/push` gains `showPetNudge`,
  `schedulePetNudge` and `cancelPetNudge`: iOS uses a `UNTimeIntervalNotification`
  trigger, Android an inexact `AlarmManager` alarm (lost on reboot; rescheduled the
  next time the app leaves the screen). No plugin was added. While the app runs, a
  transition into hungry/weak/critical/overfed, or a death, posts one nudge; on
  leaving the screen the app schedules the 2-day idle nudge and cancels it on return.
- `pet_hungry_at` is two days after now while connected (the app is about to
  leave), else after the last connect.
- On archive: the `activity-pet-sprites` "Pet card" requirement still says the card
  lets the user pick species/animation "until the pet's state is derived"; drop that
  sentence then (superseded by `app-ui/pet-card-shows-the-live-state`).

### D12: The pet is the Profile tab icon (owner request, 2026-12-03)

The owner asked, after the first demo, that the bottom bar's Profile icon be the
pet, not the avatar, and that nothing be labelled "activity pet" or "pet
notifications". So the tab icon paints the animated sprite (faded when dead), over the presence dot;
with no pet it falls back to the avatar. The owner then asked that the whole Pet card,
not only the picture, sit at the top of the Profile screen where the 'B' avatar was:
the card is the big animated pet (the avatar when there is no pet) with its name, mood,
the toggle, and the dead and no-pet states, and the username, display name and about
fields follow beneath it. The card loses its heading and the toggle reads "Nudges". The
`app-shell` change's "Bottom navigation" requirement (avatar icon) is superseded
here by `app-ui/the-pet-is-the-profile-tab-s-icon`; drop its avatar wording when
`app-shell` is archived.

## Risks / Trade-offs

- **Pet identity reaches other members on the wire before the UI shows it.** →
  Acceptable: species+name are not sensitive and ride the same `Profile` as
  display name; only display is deferred. Flagged for owner sign-off (OQ below).
- **Mood can differ slightly between a user's devices** (each derives locally). →
  Identity and death sync; mood is cosmetic and converges. Syncing the scalar at
  low frequency is a later refinement.
- **Overfeed death could feel punitive.** → Numbers are tunable; the overfeed
  limit is set generously so only sustained flooding kills.
- **Tying death to the real removal means a kicked user loses their pet.** →
  Intended: the pet *is* the removal's friendly face; Automatic re-add brings the
  user back to pick again.

## Open Questions

Resolved by the owner (2026-12-03):

- **OQ-A (numbers): resolved** — the D2/D3 locked defaults are approved.
- **OQ-B (identity on the wire): resolved** — it is acceptable that pet species+name
  travel in the `Profile` to all members now (not displayed yet) to achieve
  cross-device sync. Displaying a pet to *other* members is scoped as the follow-up
  change `activity-pet-visible-to-others`.

Still future work:

- **OQ-C:** if background message pull is added, add a server-side human-engagement
  timestamp so both the removal and the pet track the human, not the phone —
  separate change, not blocking this one.
