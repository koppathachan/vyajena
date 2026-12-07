## Why

The `activity-pet-sprites` change landed the pet art and a manual picker, deferring
the actual behaviour to "the health rules" (its OQ1–OQ3). This change is those
rules: a pet each member picks once and names, that reflects **healthy activity —
not too little (a security risk: nobody stays reachable-but-silent forever) and
not too much** — so the pet becomes the friendly face of the 7-day inactivity
removal the server already enforces.

## What Changes

- **Pick once, name it, one per user.** On first run after this ships (and for
  existing members, a one-time **blocking screen**), the member chooses a species
  and types a name. The choice is **locked until the pet dies**. The species, the
  name and the birth time live in the user's **encrypted `Profile`**, so one pet
  follows the user across all their devices.
- **Two tiny activity signals drive the seven states.**
  - *Danger (under-activity)* mirrors the server's existing inactivity clock: as a
    device nears the 7-day removal it goes `hungry → weak → critical`.
  - *Mood (volume)* is a **leaky-bucket counter** of messages the user sends
    (fills on sends, drains over time, clamped): empty reads as `hungry`, the
    healthy band as `idle`/`happy`, the top as `overfed`. One float plus a
    timestamp; message counts are metadata the server already sees (owner
    decision), on-device screen time is **not** used.
- **Death and coming back.** The pet dies two ways: **inactivity** (the real
  7-day removal — the member is kicked and returns through the existing Automatic
  re-add flow) or **sustained overfeeding** (a notification; the member is *not*
  removed). Either death unlocks the choice and shows the pick-a-pet screen again.
- **Profile tab shows the live pet.** The Pet card now paints the state derived
  from the signals and **drops the manual species/animation picker** (resolves the
  sprites change's OQ3).
- **Opt-in nudges.** A per-pet notification toggle, **off by default**, firing
  **local** notifications ("your canary is getting hungry") with no new server push.
- **Canary species.** Adds the attached canary sprite sheet as a third species
  alongside raccoon and axolotl (same core pipeline).

Out of scope (separate later changes): **others seeing your pet** in their
contacts/chats; a server-side **human-engagement timestamp** distinct from device
connect (only needed if background message pull is added later).

## Capabilities

### New Capabilities

- `activity-pet`: adds the behaviour requirements — selection and naming, the
  activity scoring and state mapping, death and re-pick, and the canary species —
  on top of the sprite/rendering requirements introduced by
  `activity-pet-sprites`.

### Modified Capabilities

- `message-content`: `Profile` gains the pet identity (species, name, birth time,
  and a death marker) so one pet syncs across a user's devices.
- `app-ui`: the one-time pick-a-pet screen, the Pet card showing derived state
  (picker removed), and the opt-in notification toggle.

## Impact

- `.proto`: `proto/vyajena/v1/content.proto` (`Profile` fields; additive and
  optional). `PROTOCOL_VERSION`: unchanged. Regenerate `pb.rs` (`cargo run -p pbgen`).
- Resolves `activity-pet-sprites` open decisions **OQ1** (health rules), **OQ2**
  (species is the user's choice and syncs via the profile) and **OQ3** (the manual
  picker goes).
- Code: `client/src/pet/` (scoring, state, death), `client/src/store/` (leaky-bucket
  state), the profile apply path, `bridge/src/api/`, generated bindings,
  `app/lib/pet/`, `app/lib/profile/`, notification plumbing, `client/assets/pet/canary.*`.
- No invariant changes. The activity score is derived from the user's own sends;
  nothing new is logged and no message content is read.
