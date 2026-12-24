# Tasks: chat-batch-fixes

The owner asked for these on 2026-12-21, before the 0.13.2 / 1.15.1 release.

## 1. Own profile
- [x] 1.1 `set_profile` stores the own row before sending and emits the change.
- [x] 1.2 `apply_own` applies an accepted own `Profile` only when no row is stored.
- [x] 1.3 Test `// spec: message-content/own-profile-changes-build-on-each-other`.

## 2. Sounds
- [x] 2.1 Blip players take no audio focus and play in the iOS ambient category.
- [x] 2.2 Video viewer and recorder hold the session; voice playback restores the default category.
- [x] 2.3 Test `// spec: app-ui/in-app-sounds-mix-with-other-audio`.

## 3. Chats row
- [x] 3.1 The pet marker ends the row; time and badges before it.
- [x] 3.2 Test `// spec: app-shell/a-chats-row-ends-with-the-pet`.

## 4. Remove a closed group
- [x] 4.1 Server: `Dms.RemoveClosedDm` accepts a closed named group; proto comment.
- [x] 4.2 Core: store removal and `apply_removed` cover a closed named group; `remove_closed_chat`.
- [x] 4.3 Bridge + app: swipe to remove a closed group, with the confirm dialog.
- [x] 4.4 Tests `// spec: message-deletion/remove-a-closed-group`,
  `// spec: message-deletion/removed-conversation-sync`.
