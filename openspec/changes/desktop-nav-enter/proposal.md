## Why

Owner feedback on the macOS app (2026-12-21):
- Pressing Enter starts a new line instead of sending.
- Tapping a contact opens their profile as a full-window page, stretched across
  the window; its Message button then opens the DM full-window too, hiding the
  two-pane shell.

## What Changes

- **App (macOS):** in the composer, Enter sends. Shift+Enter starts a new line,
  and so does Enter while an input method is composing or the mention list is
  open. Phones are unchanged.
- **App (macOS):** a contact's profile, and a DM opened from it (or from any
  "Message" inside the shell), show in the detail pane. The profile is at most
  560 points wide. The phone still pushes them.

- **App (macOS):** local notifications. The app already words and posts them
  when its window is not in front, but macOS had no handler for the
  `vyajena/push` channel, so nothing showed. `MainFlutterWindow.swift` now serves
  it (post, clear, badge, permission, click opens the chat in the detail pane).
- **App:** Escape closes the full-screen picture viewer.
- **Core:** a new device gets every profile (names, pets) from its own device in
  the lobby backfill. Before, it waited for each member's device to come online
  and re-send, so a new Mac showed no pets for days.

No open decision is resolved. Proto: `content.proto` gains
`HistoryPayload.profiles` and `KnownProfile`, which older clients ignore.

## Capabilities

### Modified Capabilities
- `desktop-macos-shell`: new requirements "Enter sends on desktop", "Contacts
  open in the detail pane", "Desktop notifications" and "Escape closes a picture".
- `device-history-sync`: new requirement "Profiles reach a new device from its
  own".

## Impact

App only: `lib/chat/composer.dart`, `lib/shell/desktop_shell.dart`, new
`lib/shell/desktop_pane.dart`, `lib/members/contacts_tab.dart`,
`lib/chat/dm_screen.dart`, `lib/chat/image_bubble.dart`,
`lib/push/open_conversation.dart`, `macos/Runner/MainFlutterWindow.swift`;
`proto/vyajena/v1/content.proto`, `client/src/engine/history.rs`,
`client/src/messaging/mod.rs`, `client/src/store/content_state.rs`. Needs an app
release (all platforms for the profile backfill: the source device must run it).
A Mac that is already linked fills in only as members re-send, unless it is
linked again.
