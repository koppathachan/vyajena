## 1. Proto / contract

- [x] 1.1 None — confirm no `.proto`, `protocol/`, server or core change; the headers
  are computed in the app from message timestamps it already renders.

## 2. App (UI)

- [x] 2.1 Factor the relative-date label (Today / Yesterday / weekday / full date)
  into a shared helper so `time_text.dart`'s list logic and the conversation
  separators stay consistent.
- [x] 2.2 In `chat/chat_screen.dart`, insert a centered day-separator item into the
  message list whenever the calendar day changes between consecutive messages (and
  before the first), at the same insertion point as the unread divider.
- [x] 2.3 Keep `message_tile.dart`'s footer on `clockText()` (time only).

## 3. Tests

- [x] 3.1 App widget test: a conversation spanning two days shows a "Yesterday" and a
  "Today" separator, and messages show clock time only
  (`// spec: app-shell/conversation-day-separators`).
- [x] 3.2 App widget test: a day separator and the unread divider both render when
  there are unread messages from today
  (`// spec: app-shell/conversation-day-separators`).

## 4. Docs

- [x] 4.1 Note the day-separator behaviour where the conversation screen is
  documented.
