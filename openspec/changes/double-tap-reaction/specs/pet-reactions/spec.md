## ADDED Requirements

### Requirement: Double tap to react
The app SHALL react with the heart when the user double-taps a message that shows the reaction
row in its long-press sheet, the user's own messages included. It SHALL follow the rules of
picking that pose in the row: it adds the heart, replaces another pose of the user's, and
removes the heart when the user already has it. A light haptic SHALL accompany it, and it SHALL
NOT add an animation. A double tap on anything that shows no reaction row SHALL do nothing. The
shortcut SHALL NOT be offered to screen readers, which use the row. The app enforces this.

#### Scenario: Alice double-taps Bob's message
- **WHEN** Alice double-taps Bob's "We got the tickets!"
- **THEN** her app calls `react` with the heart, and her pet with a heart shows under the message

#### Scenario: Again
- **WHEN** Alice double-taps the message that has her heart
- **THEN** her reaction is removed

#### Scenario: She had another reaction
- **WHEN** Alice reacted with a thumbs up and then double-taps the message
- **THEN** the heart replaces her thumbs up

#### Scenario: Not on these
- **WHEN** Alice double-taps a deleted message, a message still being sent, or a system line
- **THEN** her app does not call `react`

#### Scenario: Two slow taps
- **WHEN** Alice taps a message, waits a second and taps it again
- **THEN** her app does not call `react`

### Requirement: Single taps are not delayed
The app SHALL give a tap on a link, a mention, a picture, a video, a card, a play button, a reply
quote or the reactions under a message to that element when the finger lifts, without waiting
for a second tap, and SHALL NOT count it towards a double tap on the message. The app enforces
this.

#### Scenario: A link
- **WHEN** Alice taps a link in Bob's message once
- **THEN** the link sheet opens without waiting for the double-tap time, and nothing is reacted

#### Scenario: A picture
- **WHEN** Alice taps Bob's picture once
- **THEN** it opens full screen without waiting for the double-tap time, and nothing is reacted

#### Scenario: A picture's caption
- **WHEN** Alice double-taps the caption under Bob's picture
- **THEN** her heart shows under the message and the picture does not open
