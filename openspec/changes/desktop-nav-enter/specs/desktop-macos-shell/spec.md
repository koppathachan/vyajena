## ADDED Requirements

### Requirement: Enter sends on desktop
On macOS, pressing Enter in the composer MUST send the message, as the Send
button does. Shift+Enter MUST start a new line instead, and so MUST Enter while
an input method is composing text or the mention list is open. On a phone, the
return key MUST keep starting a new line. The app enforces this.

#### Scenario: Enter sends
- **WHEN** Alice types "hi" in the lobby composer on macOS and presses Enter
- **THEN** the app sends "hi" through the core's `sendText` and clears the composer

#### Scenario: Shift+Enter is a new line
- **WHEN** Alice presses Shift+Enter in the composer on macOS
- **THEN** nothing is sent

#### Scenario: Phones are unchanged
- **WHEN** Alice presses return in the composer on her phone
- **THEN** nothing is sent

### Requirement: Contacts open in the detail pane
On macOS, tapping another member in Contacts MUST show that member's profile in
the detail pane, at most 560 points wide, with the rail and the contacts list
still visible. Its Message button, and any Message inside the shell, MUST open
the DM in the detail pane, not as a full-window page. The app enforces this.

#### Scenario: Bob's profile, then his DM
- **WHEN** Alice clicks Bob in Contacts on macOS and then clicks Message
- **THEN** Bob's profile, and then the DM with Bob, show in the detail pane while
  the rail and the contacts list stay visible

### Requirement: Desktop notifications
On macOS, a message that arrives while the app's window is not in front MUST post
a local notification with the same wording as the phone's (a type and a count, no
sender, no text), after asking the user's permission once. Clicking it MUST bring
the window forward and open that chat in the detail pane. The Mac registers no
push token. The app enforces this.

#### Scenario: A message while Alice is in another app
- **WHEN** Bob writes to the lobby while Alice's Vyajena window is behind another
  app on her Mac
- **THEN** macOS shows "New message in the lobby" (at her detail level), and
  clicking it opens the lobby in the detail pane

### Requirement: Escape closes a picture
Pressing Escape in the full-screen picture viewer MUST close it and return to the
conversation. The app enforces this.

#### Scenario: Escape
- **WHEN** Alice opens a picture full screen and presses Escape
- **THEN** the viewer closes
