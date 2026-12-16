## Why

With the app in front, a message arriving in a chat other than the one on screen
gives no alert: the server sends no push to a connected device and the app
records the arrival silently. The owner decided to add an in-app cue.

## What Changes

- A short banner and the arcade receive sound for a new message in any chat other
  than the one on screen, while the app is in front. Tapping the banner opens
  that chat.
- No cue for the open chat, own messages (any device), deleted rows, game moves,
  or muted/closed chats.
- The sound follows the existing sound toggle and Arcade theme; off means
  banner only. One banner per chat at a time, at most one sound per 2 s.
- A message that got a cue is not announced again by the local notification
  when the app backgrounds.
- No server, proto or push-payload change. `.proto` files touched: none.

## Decisions resolved

None open. The banner's second line is the same wording the local notification
shows (count and chat); the sender's display name is added on screen only.
