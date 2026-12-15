# Release notes — 1.12.0

## What's new

- **Game rooms.** An admin can create a dedicated game group once and play many
  games inside it, alongside the usual named groups and DMs.
- **La Pipopipette.** Play the classic dots-and-boxes game right inside a chat:
  take turns drawing lines, close a box to score, and claim the most boxes to win.
- **A proper game-over moment.** When a game finishes you now see a clear
  **You win / You lose / Tie** result with the final score, and you get a
  notification when a game you were playing ends.
- **Message notifications clear when you read.** Opening a chat now dismisses its
  unread-message notifications — you no longer have to send a message first to
  clear them.

## Notes

- Internal: added referee microservice crates that stay dormant unless a
  self-hoster chooses to deploy them. No change to the app for everyone else.
