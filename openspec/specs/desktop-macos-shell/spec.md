# desktop-macos-shell Specification

## Purpose
TBD - created by archiving change desktop-macos. Update Purpose after archive.
## Requirements
### Requirement: Two-pane desktop layout

On macOS the app MUST present a two-pane layout — the chat list and the open
conversation side by side — instead of the mobile 3-tab navigation. Selecting a
chat in the list updates the conversation pane in place without a full-screen
push.

#### Scenario: Selecting a chat updates the detail pane

- **WHEN** Alice clicks a chat in the list pane on macOS
- **THEN** that conversation opens in the adjacent detail pane while the list
  pane stays visible

### Requirement: Menu-bar presence and launch-at-login

The macOS app MUST run with a menu-bar/tray presence and MUST offer a
launch-at-login option, so the persistent engine connection can stay live while
the main window is closed.

#### Scenario: App keeps running with the window closed

- **WHEN** Alice closes the main window but leaves the app running
- **THEN** the app remains present in the menu bar and its engine connection
  stays open to receive messages

#### Scenario: Launch at login is offered

- **WHEN** Alice opens the app's settings on macOS
- **THEN** a launch-at-login toggle is available

### Requirement: Video-send affordance withheld on desktop

The macOS UI MUST hide or disable the video-send affordance in v1 while keeping
text and image send available, and MUST render video it receives. No desktop
control initiates a video transcode or send.

#### Scenario: Compose bar on macOS offers no video send

- **WHEN** Alice opens the composer in a conversation on macOS
- **THEN** she can send text and a picture, and the video-send control is absent
  or disabled

### Requirement: Desktop UI preserves the view-only invariant

The macOS UI MUST never open a network connection and MUST never store, log or
send decrypted text or pictures; it reaches the core only through the single
`CoreService` door to the bridge, exactly as the mobile app does. This is a
client-enforced invariant.

#### Scenario: UI talks only to the core

- **WHEN** the macOS UI needs to send or display a message
- **THEN** it calls the Rust core through `CoreService`, and no networking or
  plaintext persistence happens in Dart

