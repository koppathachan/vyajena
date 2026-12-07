## ADDED Requirements

### Requirement: Pet identity travels in the profile
A user SHALL carry their pet's identity — species, name, birth time, and, once it
has died, a death marker (its cause) — in their `Profile` body, so one pet follows
the user across their devices. Clients SHALL apply pet identity only to the user
whose device sent it, exactly as they do display name and about, and SHALL treat
the fields as optional so an older client ignores them. The pet's live activity
state is **not** carried here; only its identity and death are. The client enforces
this.

#### Scenario: Alice's pet syncs to her other device
- **WHEN** Alice picks "Noodle" the axolotl on her phone, which sends a `Profile`
  with the pet species and name set
- **THEN** her tablet applies it and shows "Noodle" without prompting a second pick

#### Scenario: Death syncs and reopens the choice
- **WHEN** Alice's phone marks the pet dead by overfeeding and sends a `Profile`
  with the death marker set
- **THEN** her tablet shows the same death and the pick-a-pet screen

#### Scenario: Older client ignores pet fields
- **WHEN** a member on an app that predates this change receives Alice's `Profile`
  carrying pet fields
- **THEN** that client still shows "Ali (alice)" and drops the unknown pet fields

### Requirement: Pet identity merges, never replaces
A client SHALL apply a received `Profile`'s pet fields to the stored pet identity
of the sending user by merging: a `Profile` that carries no pet fields (one from
an older client, or a display-name edit) SHALL leave the stored identity
untouched, and death SHALL be expressed only by the death marker, never by the
absence of fields. A carried identity SHALL replace the stored one only when it is
newer (a later birth time, or the same birth time with a death marker the stored
one lacks), so a delayed older `Profile` cannot revive or overwrite the pet. A pet
is alive when it has no death time or its birth time is later than its death time.
A device sending a `Profile` SHALL include the user's current pet identity. The
client enforces this.

#### Scenario: An older client's profile edit keeps the pet
- **WHEN** Alice's old tablet, which knows no pet fields, sends a `Profile` that
  changes only her display name, and her phone then receives it
- **THEN** the phone still shows "Noodle" the axolotl alive, with the new display name

#### Scenario: A delayed older pick cannot overwrite a newer one
- **WHEN** Alice's tablet receives the `Profile` that picked "Pip" after she
  re-picked "Noodle" (a later birth time)
- **THEN** the tablet keeps "Noodle"

#### Scenario: A re-pick after death revives
- **WHEN** Alice's pet "Pip" died (death marker) and she picks "Noodle", a `Profile`
  with a later birth time and no death time
- **THEN** her devices show "Noodle" alive
