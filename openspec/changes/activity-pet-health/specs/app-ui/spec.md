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
The Profile tab SHALL open with the Pet card, the first thing on the screen where the
round avatar used to be, above the username, display name and about fields. The card
SHALL hold the pet as a big picture, painted in the animation the core derives from the
user's activity (faded when dead), and beneath it the pet's name, its mood and the
Nudges control. With no pet yet the card SHALL show the user's avatar in the picture's
place and a way to choose a pet. The screen SHALL NOT offer the manual species/animation
picker. When the pet is dead the card SHALL show the death and a way to pick again. The
app enforces this.

#### Scenario: Alice sees her pet's mood
- **WHEN** Alice opens the Profile tab with a healthy, named pet
- **THEN** the first thing on the screen is the Pet card with the idling pet, "Noodle"
  and its mood, with no species or animation picker, and the profile fields follow it

#### Scenario: No pet yet
- **WHEN** Bob has no pet
- **THEN** the Pet card shows his avatar, "You have no pet yet." and a "Choose a pet"
  control

#### Scenario: Dead pet offers a new one
- **WHEN** Alice's pet has died
- **THEN** the Pet card shows the death and a control that reopens the pick-a-pet screen

### Requirement: The pet is the Profile tab's icon
The bottom bar's Profile destination SHALL show the user's pet, animated in the
state the core derives, in place of the round avatar, and SHALL keep the
manual-presence dot on it. A dead pet SHALL show faded; a user with no
pet (before the pick) SHALL see the avatar. The Pet card SHALL carry no "Activity
pet" heading: the pet and its name speak for themselves. The app enforces this.

#### Scenario: Alice's pet is her tab
- **WHEN** Alice has a pet "Noodle" in the `Hungry` state
- **THEN** the Profile tab shows the hungry sprite with her presence dot, and no
  avatar monogram

#### Scenario: No pet yet
- **WHEN** Bob has no pet
- **THEN** the Profile tab shows his avatar as before

### Requirement: Pet nudges are opt-in
The app SHALL default pet nudges to off and SHALL fire them only after the user
turns them on for the pet. The control SHALL be labelled "Nudges" (no "pet" or
"activity" wording). When on, nudges SHALL be local notifications the device raises
from the pet's own state, needing no new server push. The app enforces this.

#### Scenario: Off by default
- **WHEN** Alice has not touched the nudges toggle
- **THEN** the app raises no pet nudges

#### Scenario: Opted-in hunger nudge
- **WHEN** Alice turns nudges on and her pet later becomes `Hungry`
- **THEN** the app raises a local notification that her pet is getting hungry
