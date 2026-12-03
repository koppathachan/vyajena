## 1. Proto / contract

- [ ] 1.1 None — confirm no `.proto`, `protocol/`, server or core change; the row
  order, density and avatars all come from `ChatSummary` data the app already has
  (including `lastMessageAtMs`).

## 2. App (ordering)

- [ ] 2.1 `chat/chat_list_screen.dart` `_arranged()`: sort active rows by
  `lastMessageAtMs` descending instead of the rank band; do not pin the lobby; a
  conversation with no `lastMessageAtMs` sorts to the bottom of the active rows.
- [ ] 2.2 Keep closed DMs greyed below the active rows with the `delete-messages`
  swipe-to-remove affordance (unchanged).

## 3. App (styling)

- [ ] 3.1 Apply the compact row density (shared density token) to the chats-list row
  in `chat_preview.dart`.
- [ ] 3.2 `shell/avatars.dart`: give named groups an avatar distinct from a DM
  monogram (multi-tile / people treatment) and the lobby a distinct system tile;
  keep the lobby's italic name + tint so it is findable unpinned.

## 4. Tests

- [ ] 4.1 App widget test: rows are ordered by `lastMessageAtMs` with the lobby not
  pinned, and the lobby still renders its distinct styling when it sorts below DMs
  (`// spec: app-shell/chats-list`).
- [ ] 4.2 App widget test: a named-group row and the lobby row render avatars
  distinct from a DM monogram (`// spec: app-shell/chats-list`).

## 5. Docs

- [ ] 5.1 Where the chats-list behaviour is documented, note the activity sort,
  unpinned lobby, compact density and distinct avatars; flag that the subtitle
  content is reconciled with `about-chat-list` once the owner picks rotation vs.
  static `about`.
