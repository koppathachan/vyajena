## 1. Proto / contract

- [ ] 1.1 None — confirm no `.proto`, `protocol/`, server or core change; the app bar
  is laid out from the conversation name the app already renders.

## 2. App (UI)

- [ ] 2.1 `chat/chat_screen.dart` app bar: make the title wrap to at most two lines
  and auto-shrink only to a readable floor (~11 px), capping and ellipsising an
  over-long name (~44 chars) — for both a named group's name and a DM peer's name.
- [ ] 2.2 Remove the members / presence subtitle from the app bar; member and device
  info stays on the member profile (`shell-nav-consistency`).

## 3. Tests

- [ ] 3.1 App widget test: a long group name wraps to two lines, shrinks no smaller
  than the floor, ellipsises past the cap, and no subtitle is shown
  (`// spec: app-shell/conversation-screen`).
- [ ] 3.2 App widget test: a DM shows the peer name as the title with no
  members/presence subtitle (`// spec: app-shell/conversation-screen`).

## 4. Docs

- [ ] 4.1 Note the two-line shrinking title and the dropped subtitle where the
  conversation screen is documented.
