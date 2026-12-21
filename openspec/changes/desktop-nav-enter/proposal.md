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

No open decision is resolved. No `.proto` file changes.

## Capabilities

### Modified Capabilities
- `desktop-macos-shell`: new requirements "Enter sends on desktop" and
  "Contacts open in the detail pane".

## Impact

App only: `lib/chat/composer.dart`, `lib/shell/desktop_shell.dart`, new
`lib/shell/desktop_pane.dart`, `lib/members/contacts_tab.dart`,
`lib/chat/dm_screen.dart`. Needs an app release (macOS).
