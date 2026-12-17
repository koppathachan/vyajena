## ADDED Requirements

### Requirement: Coarse pet state travels in the profile
A user SHALL carry a coarse pet state — one of `Healthy`, `Hungry`, `Weak`,
`Overfed`, `Dead` — in their `Profile`, so other members can show it. The client
SHALL re-send the `Profile` only when the coarse state changes band and at most once
per the `PET_STATE_MIN_RESEND` interval, and SHALL NOT share the live animation, the
leaky-bucket value, idle days, or any message count or timestamp. The field is
optional, so an older client ignores it. The client enforces this.

#### Scenario: Alice's pet gets hungry and others learn the band
- **WHEN** Alice's live pet crosses from a `Healthy` band into `Hungry` and the
  minimum interval has passed
- **THEN** her client sends one `Profile` with the coarse state `Hungry`, and other
  members apply it to Alice

#### Scenario: A bobbing healthy pet sends nothing
- **WHEN** Alice's pet moves between `Idle`, `Happy` and `Sleeping`, all of which are
  the `Healthy` band
- **THEN** her client re-sends no `Profile`, because the coarse band did not change

#### Scenario: Only a coarse band is shared
- **WHEN** Bob receives Alice's `Profile` with coarse state `Weak`
- **THEN** Bob's client learns only the band `Weak`, never her fullness, idle days or
  message counts
