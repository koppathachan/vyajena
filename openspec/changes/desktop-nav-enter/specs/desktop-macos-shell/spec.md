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
