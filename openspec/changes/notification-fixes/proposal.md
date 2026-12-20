## Why

The owner tested release 1.13.0+23 on an test iPhone and a test Android phone and found
a batch of notification, unread-count and game-card bugs:

- iOS closed-app pushes show the generic "New message" with the system sound,
  even on the Arcade theme: the Notification Service Extension only rewrites the
  alert from the app's `wakeSnapshot`, which is empty once everything was read,
  so it changes neither the words nor the sound.
- The in-app banner replays for backlog delivered on reconnect or resume.
- Unread counts disagree: game moves count as unread, the DM total includes
  muted and closed chats, and the app badge only updates when the app pauses.
- In La Pipopipette nobody can tell which line was drawn last, and the UI calls
  it "Dots and Boxes".
- A zoomed picture gets stuck: the viewer's swipe-to-dismiss steals pans.
- A closed group's menu still offers add/remove member, rename and close.

## What Changes

- **Owner-approved invariant change (2026-12-16):** the APNs wake payload carries
  the number of `APPLICATION` messages queued for that one device (custom key
  `queued`). Still no content, sender, `group_id` or conversation type. FCM is
  unchanged. The NSE shows "N new messages" from it and decrypts nothing.
- The NSE picks its sound from an App Group key the app writes whenever the
  theme changes (Arcade → `arcade_recv.caf`), never from `wakeSnapshot`.
- The in-app cue fires only for messages that arrive live, after catch-up.
- One core unread rule: received, user-visible, non-game messages after the read
  mark. Totals (DM total, badge, notification summary) leave out muted and
  closed chats. The badge refreshes on every change.
- The last drawn line blinks in the mover's colour; the core reports the last
  move and its mover.
- The UI names the game "La Pipopipette".
- The picture viewer detects swipe-to-dismiss in `onInteractionEnd`, only at
  the fitted size.
- A closed group's menu shows only Members and Mute.
- Sound items (toggle removed, game sounds) amend the open `arcade-sounds` change.

`.proto` files touched: none. The APNs payload is JSON built in
`server/src/push/payload.rs`.

## Decisions resolved

- Count in the iOS push (owner, 2026-12-16): yes, a per-device queued count on
  APNs only. A full decrypt in the NSE stays deferred: two processes advancing
  one MLS ratchet would need a cross-process lock.
- Muted and closed chats (owner asked for one rule): they keep their own row
  count but never count toward any total or the badge.
- Game events never count as unread except the `GameStart` invite card.
