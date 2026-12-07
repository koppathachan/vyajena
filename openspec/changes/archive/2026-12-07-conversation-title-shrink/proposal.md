## Why

The opened conversation's app bar shows a **title and a subtitle** (`app-shell`'s
Conversation screen, as trimmed by `shell-nav-consistency`). The subtitle carried a
members / presence line that `shell-nav-consistency` already made redundant — the
members list was retired and the device count moved to the member profile — and a
long group name or DM peer name overflows the single-line title. The owner wants the
header to **give the name room and drop the stale subtitle**: the title wraps to two
lines, shrinks only to a readable floor, and caps an over-long name with an ellipsis.

This is **presentation-only** on the conversation app bar. Nothing on the wire, the
server or the core changes. (With the Arcade restyle landed, this is effectively
theme-independent — there is no longer any other theme to gate it against.)

## What Changes

- **Title gets two lines.** The conversation title (a named group's name or a DM
  peer's name) wraps to **at most two lines** instead of one.
- **Readable shrink floor.** The title may auto-shrink to fit, but only down to a
  readable minimum size (~11 px), never smaller.
- **Length cap.** An over-long name is capped (~44 characters) and ellipsised beyond
  the cap, so it cannot grow unbounded even across two lines.
- **Drop the members / presence subtitle.** The app bar no longer shows a members or
  presence subtitle line; the member/device information lives on the member profile
  (`shell-nav-consistency`).
- **No proto / server / core change** — the app bar is laid out from the name the app
  already has.
- **Out of scope:** the day-separator headers (separate change
  `conversation-day-separators`); the overflow menu (already trimmed by
  `shell-nav-consistency`); the chats-list rows.

## Open decisions (owner)

- None blocking. The exact readable floor (~11 px) and length cap (~44 chars) are
  tuning values settled at implementation from the demo; the normative rule is
  "two-line wrap, shrink to a readable floor, cap and ellipsise an over-long name, no
  members/presence subtitle".

## Proto files touched

- None. No `.proto`, `protocol/`, server or core change; the app relays out the app
  bar from the conversation name it already renders.

## Capabilities

### Modified Capabilities

- `app-shell`: the Conversation screen's app bar shows a two-line, shrinking,
  length-capped title and **no** members/presence subtitle. (Modifies the existing
  **Conversation screen** requirement — the version already modified by
  `shell-nav-consistency`; `app-shell` is pending, so this is reconciled at archive —
  see `design.md`.)

## Impact

- **App (`app/`):** `chat/chat_screen.dart` app bar — the title widget wraps to two
  lines with `FittedBox`/auto-size down to a floor and an ellipsis past the cap, and
  the members/presence subtitle is removed.
- **Depends on / references:** `app-shell` (the Conversation screen — **pending**) and
  `shell-nav-consistency` (**landed**: retired the members list, moved the device
  count to the member profile, trimmed the overflow menu). This change removes the
  now-redundant subtitle those changes left behind.
