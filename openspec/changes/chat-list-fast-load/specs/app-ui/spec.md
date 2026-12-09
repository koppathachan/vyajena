## MODIFIED Requirements

### Requirement: Arcade motion
Motion SHALL use stepped curves only. Hover and press SHALL take 200ms in 10
steps; an entrance slide 800ms in 10 steps with a 120ms stagger; a float one
3s loop of at most 8 frames, each a whole number of pixels high (a sprite's
jump, never a glide). The Profile avatar, the chat list's row icons and the
Contacts tab's icons float, each from its own point in the loop. The message list SHALL have no entrance or hover motion. Text scale SHALL
be capped at 1.3. When the system asks to reduce motion, the app SHALL run no
animation or transition of its own.

#### Scenario: Chat list and screens slide in once
- **WHEN** the chat list or the Profile, Contacts or join screen first appears
- **THEN** its rows slide up into place in 10 steps, 120ms apart, and a row does not
  slide in again when it is scrolled back or the list reloads

#### Scenario: The chat list's first screen slides in evenly
- **WHEN** the chat list first appears with more rows on screen than six
- **THEN** every row on that screen starts its slide 120ms after the row above it,
  down to the last one, rather than the later rows starting together; a row first
  scrolled into view afterwards slides in without waiting

#### Scenario: Icons bob like sprites
- **WHEN** the chat list or the Contacts tab is shown
- **THEN** each row's icon bobs up and down by whole pixels a few times a
  second, not in step with its neighbours

#### Scenario: Message list stays instant
- **WHEN** a message arrives in a chat
- **THEN** it appears with no entrance animation

#### Scenario: Reduced motion
- **WHEN** the phone's reduce-motion setting is on
- **THEN** no entrance, float or connection pulse runs
