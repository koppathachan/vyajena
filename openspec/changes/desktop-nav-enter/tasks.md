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
