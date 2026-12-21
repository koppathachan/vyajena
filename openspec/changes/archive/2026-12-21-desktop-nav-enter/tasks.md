# Tasks: desktop-nav-enter

The owner asked for it directly (2026-12-21).

## 1. App
- [x] 1.1 `composer.dart`: Enter sends on macOS (`enterSends`), Shift+Enter newline.
- [x] 1.2 `desktop_pane.dart`, `desktop_shell.dart`: the detail pane shows a member
  profile (max 560 wide) or a DM.
- [x] 1.3 `contacts_tab.dart`, `dm_screen.dart`: use the pane when there is one.
- [x] 1.4 Tests:
  - `// spec: desktop-macos-shell/enter-sends-on-desktop`
  - `// spec: desktop-macos-shell/contacts-open-in-the-detail-pane`

## 2. Desktop notifications, Escape, profile backfill (owner, 2026-12-21)
- [x] 2.1 `MainFlutterWindow.swift`: serve `vyajena/push` on macOS.
- [x] 2.2 `open_conversation.dart`, `desktop_pane.dart`: a clicked notification opens
  in the detail pane.
- [x] 2.3 `image_bubble.dart`: Escape closes the viewer.
- [x] 2.4 Proto first: `HistoryPayload.profiles`, `KnownProfile`; `cargo run -p pbgen`.
- [x] 2.5 Core: serve profiles in the first lobby chunk; merge only unknown users.
- [x] 2.6 Tests:
  - `// spec: desktop-macos-shell/desktop-notifications`
  - `// spec: desktop-macos-shell/escape-closes-a-picture`
  - `// spec: device-history-sync/profiles-reach-a-new-device-from-its-own`
