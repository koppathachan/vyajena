## 1. Proto / contract

- [x] 1.1 None — confirm no `.proto`, `protocol/`, server or core change; the row
  order, density and avatars all come from `ChatSummary` data the app already has
  (including `lastMessageAtMs`).

## 2. App (ordering)

- [x] 2.1 `chat/chat_list_screen.dart` `_arranged()`: sort active rows by
  `lastMessageAtMs` descending instead of the rank band; do not pin the lobby; a
  conversation with no `lastMessageAtMs` sorts to the bottom of the active rows.
- [x] 2.2 Keep closed DMs greyed below the active rows with the `delete-messages`
  swipe-to-remove affordance (unchanged).

## 3. App (styling)

- [x] 3.1 Make the chats-list row single-line with a compact density (shared density
  token) in `chat_preview.dart`, the subtitle inline beside the name (muted,
  ellipsised).
- [x] 3.2 `shell/avatars.dart`: give named groups an avatar distinct from a DM
  monogram (multi-tile / people treatment) and the lobby a distinct system tile;
  keep the lobby's italic name + tint so it is findable unpinned.

## 4. App (inline subtitle + rotation)

- [x] 4.1 Pick the inline subtitle by row type: open DM with `about` → rotator
  (preview↔`about`); open DM without `about` and named group → preview only; lobby →
  the fixed label.
- [x] 4.2 Implement the per-row rotator: open on the preview, switch to the `about`
  (italic) after a staggered initial delay, alternate on an interval, cross-fade
  opacity; randomise/stagger per row (demo: 2–6 s initial, 4–8 s interval,
  ~0.22 s fade). It MUST NOT re-order rows or affect the timestamp/unread count.

## 5. Tests

- [x] 5.1 App widget test: rows are ordered by `lastMessageAtMs` with the lobby not
  pinned, and the lobby still renders its distinct styling when it sorts below DMs
  (`// spec: app-shell/chats-list`).
- [x] 5.2 App widget test: a named-group row and the lobby row render avatars
  distinct from a DM monogram (`// spec: app-shell/chats-list`).
- [x] 5.3 App widget test: a DM with a peer `about` opens on the preview then rotates
  to the `about`; a DM with no `about`, and a named group, show the preview and never
  rotate; the lobby shows the fixed label (`// spec: app-shell/chats-list`).

## 6. Docs

- [x] 6.1 Where the chats-list behaviour is documented, note the activity sort,
  unpinned lobby, compact single-line density, distinct avatars and the DM-subtitle
  rotation; record that it supersedes `about-chat-list`'s static-about rule (flag to
  the tracker to retire that requirement at archive).

## 7. Owner demo feedback

- [x] 7.1 `shell/inline_title.dart`: a name too long for its share wraps whole to two
  lines with the subtitle after it; widget test (`// spec: app-shell/chats-list`).
