## ADDED Requirements

### Requirement: Channels tab
The Channels tab SHALL show every channel that is not archived in one list, `#lobby` first,
not split into joined and not joined. A channel the user has not joined SHALL show a Join
button, and joining SHALL leave it in its place. A joined channel SHALL show its unread
count. Opening a channel SHALL show it whether or not the user joined it, titled with its
name and no `#`. The Chats tab SHALL no longer have a Channels button. On desktop the
navigation rail SHALL have the same destination, under the same condition, and a channel
SHALL open in the detail pane. The app enforces this.

#### Scenario: Join from the list
- **WHEN** Bob taps Join on `music`
- **THEN** the core calls `Prefs.SetChannelSubscription`, the button goes away and `music`
  stays where it was in the list

### Requirement: A new channel shows a dot
The Channels tab SHALL show a dot while the device knows a channel, not archived and not
joined, that the user has not yet had in view in the Channels list. Opening the tab SHALL
clear it. The dot SHALL NOT change any unread count, the app badge or notifications, and what
was seen SHALL stay on the device. The client enforces this.

#### Scenario: The admin creates a channel
- **WHEN** the admin creates `films` and Bob's phone receives the `ChannelDirectory`
- **THEN** Bob's Channels tab shows a dot, `films` adds nothing to his unread count, and the
  dot is gone once he opens the tab

## MODIFIED Requirements

### Requirement: Bottom navigation
The app SHALL present a bottom navigation bar with four destinations — Chats, Channels,
Contacts and Profile — where the Channels destination has a `#` icon and is present only
when this device has the channels group, or is an admin's on a server that knows channels
(so the first channel can be created), and the Profile destination's icon is the user's own round
avatar (their profile photo, or a monogram when none), not a gear. Selecting Profile
SHALL open the user's profile, settings and server info. Switching tabs SHALL
preserve each tab's state and scroll, and SHALL NOT discard a half-typed message in
an open conversation. The app enforces this.

#### Scenario: Four tabs
- **WHEN** the app opens on a device in the channels group
- **THEN** it shows a bottom bar with Chats, Channels, Contacts and a Profile tab whose
  icon is the user's round avatar

#### Scenario: No channels group
- **WHEN** the app opens on a member's device that is not in the channels group
- **THEN** the bar shows Chats, Contacts and Profile

#### Scenario: Avatar opens profile, not a gear
- **WHEN** the user taps the avatar tab
- **THEN** the app opens the profile/settings/server-info screen
