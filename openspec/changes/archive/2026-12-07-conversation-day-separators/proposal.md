## Why

Inside an opened conversation, every message footer shows only a **clock time**
(`message_tile.dart` `clockText()`), and the message list has only the unread "New
messages" divider (`chat_screen.dart` `_withDivider` / `_NewMessagesDivider`) — there
is **no date**. A conversation that spans days reads as one undated stream, so the
user cannot tell which day a message belongs to (owner bug #4). The standard fix,
which the owner approved, is **centered day-separator headers** between messages when
the calendar day changes.

This is **theme-independent** presentation (it is a bug fix, not part of the visual
redesign) and reuses logic the app already has: `time_text.dart` `listTimeText`
already renders Today / Yesterday / weekday / short-date for the chats list.

## What Changes

- **Day-separator headers in the conversation.** A centered header is inserted into
  the message list whenever the calendar day changes between consecutive messages,
  labelled relative to today — "Today", "Yesterday", the weekday name within the past
  week, otherwise the full date.
- **Each message keeps its clock time.** The per-message footer still shows only the
  time; the day is now carried by the separators.
- **Coexists with the unread divider.** The existing "New messages" divider is
  unaffected; both can appear in the same list.
- **No proto / server / core change** — the separators are computed in the app from
  message timestamps it already has.
- **Out of scope:** the chats-list row timestamp (already adaptive via
  `listTimeText`); any change to message ordering or grouping other than inserting
  headers.

## Open decisions (owner)

- None. The owner approved day separators as the "standard way" (2026-12-03) and the
  relative-label scheme (Today / Yesterday / weekday / full date).

## Proto files touched

- None. No `.proto`, `protocol/`, server or core change; the headers are derived in
  the app from the message timestamps already rendered.

## Capabilities

### Modified Capabilities

- `app-shell`: the conversation screen gains day-separator headers between messages
  on day change, while each message keeps its clock time. (Adds a new requirement to
  the `app-shell` capability; `app-shell` is a pending change — see `design.md`.)

## Impact

- **App (`app/`):** `chat/chat_screen.dart` inserts day-separator items into the
  message list (the same place as the unread divider), using `time_text.dart`'s
  relative-date logic; `message_tile.dart` keeps `clockText()` for the per-message
  footer.
- **Depends on / references:** `app-shell` (the Conversation screen — a **pending**
  change) and `time_text.dart` (existing relative-date helper). Lowest-risk of the
  list-redesign items: pure presentation, theme-independent.
