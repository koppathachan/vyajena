## Context

- `chat/chat_screen.dart` builds the message list and already inserts one special
  item, the unread **"New messages"** divider (`_withDivider` / `_NewMessagesDivider`).
- `message_tile.dart` renders each message; its footer uses `clockText()` — **time
  only**, no date.
- `time_text.dart` already has `listTimeText`, which maps a timestamp to
  Today-time / "Yesterday" / weekday / short-date for the **chats list**. The
  relative-date logic to reuse already exists.
- The gap is purely in the opened conversation: a multi-day thread shows no day
  boundary.

## Goals / Non-Goals

**Goals**
- Make the day a message belongs to obvious, with a familiar centered day header.
- Reuse the existing relative-date logic; keep the per-message clock time.
- Theme-independent (this is bug #4, not the visual redesign).

**Non-Goals**
- Changing the chats-list timestamps (already adaptive).
- Changing message ordering, grouping or the unread divider.
- Any wire / server / core change.

## Decisions

### D1. Where the header goes *(owner-approved "standard way", 2026-12-03)*

- Insert a **centered day-separator header** into the message list whenever the
  calendar day differs between two consecutive messages (and before the first
  message). This is the same insertion point as the unread divider.

### D2. Header label

- Relative to today: **"Today"**, **"Yesterday"**, the **weekday name** for a day
  within the past week, otherwise the **full date** (e.g. "3 Dec"). Derived from the
  same relative-date logic as `listTimeText`; factor out a shared helper if needed so
  the list and the conversation stay consistent.

### D3. Per-message time unchanged

- Each message footer keeps `clockText()` (time only). The day now comes from the
  separators, so the footer need not repeat it.

### D4. Coexistence with the unread divider

- The "New messages" divider is independent and unchanged; both a day separator and
  the unread divider can appear in the same list (e.g. a day header followed by the
  unread divider).

```mermaid
flowchart TB
  H1["— Yesterday —"] --> M1["Bob 21:40"] --> M2["Alice 21:42"]
  M2 --> H2["— Today —"] --> UD["— New messages —"] --> M3["Bob 09:05"]
```

## Notes on sequencing

- `app-shell` is a **pending** change, not yet archived into `specs/`. This change
  **ADDS** a new requirement to the `app-shell` capability (a purely additive
  presentation rule that does not contradict the existing **Conversation screen**
  requirement), so there is no MODIFY conflict with `conversation-title-shrink`,
  which modifies that requirement. `openspec validate --strict` passes on this form.
