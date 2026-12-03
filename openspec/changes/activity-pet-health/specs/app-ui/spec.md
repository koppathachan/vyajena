## ADDED Requirements

### Requirement: Pick-a-pet screen
The app SHALL show a one-time blocking screen that asks the user to choose a
species and type a name before they can proceed, both when a new member joins and,
once, when an existing member upgrades to this version without a pet. Confirming
SHALL write the choice to the user's `Profile` through the core. The app enforces
this.

#### Scenario: Existing member upgrades
- **WHEN** Bob updates to this version and has no pet yet
- **THEN** the app shows the pick-a-pet screen and does not open the chats until he
  picks a species and names it

#### Scenario: Name is required
- **WHEN** Bob picks `Raccoon` but leaves the name empty
- **THEN** the app keeps the confirm action disabled until he types a name within
  the length limit

#### Scenario: A death reopens the choice, which may be put off
- **WHEN** Alice's pet "Noodle" has died of hunger
- **THEN** the app shows the pick-a-pet screen with "Noodle died of hunger", offering
  "Later"; until she picks, the Pet card shows the death and a way to pick again

### Requirement: Pet card shows the live state
The Profile tab's Pet card SHALL paint the animation the core derives from the
user's activity and SHALL NOT offer the manual species/animation picker. It SHALL
show the pet's name, and when the pet is dead it SHALL show the death and a way to
pick again. The app enforces this.

#### Scenario: Alice sees her pet's mood
- **WHEN** Alice opens the Profile tab with a healthy, named pet
- **THEN** the Pet card shows "Noodle" idling, with no species or animation picker

#### Scenario: Dead pet offers a new one
- **WHEN** Alice's pet has died
- **THEN** the Pet card shows the death and a control that reopens the pick-a-pet screen

### Requirement: Pet nudges are opt-in
The app SHALL default pet notifications to off and SHALL fire them only after the
user turns them on for the pet. When on, nudges SHALL be local notifications the
device raises from the pet's own state, needing no new server push. The app
enforces this.

#### Scenario: Off by default
- **WHEN** Alice has not touched the pet notification toggle
- **THEN** the app raises no pet notifications

#### Scenario: Opted-in hunger nudge
- **WHEN** Alice turns pet notifications on and her pet later becomes `Hungry`
- **THEN** the app raises a local notification that her pet is getting hungry
