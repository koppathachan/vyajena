# Release notes — 1.12.0

What's new since 1.11.x (the last public App Store release).

## Games
- **Play games inside a chat.** New **La Pipopipette** (dots and boxes): take
  turns drawing lines, close a box to score, most boxes wins.
- **Game rooms.** An admin can create a dedicated game group once and play many
  games in it, alongside normal groups and DMs.
- **A proper game-over moment** — a first-person **You win / You lose / Tie**
  with the final score, plus a notification when a game you were in ends.

## Notifications
- **Read clears notifications.** Opening a chat now dismisses its unread-message
  notifications — no need to send a message first.

## Sound & polish
- **Arcade sounds** for sending and for notifications (on the arcade theme).
- Several fixes: unsent message drafts clear properly, you can **name your pet
  and set its pronouns**, and a tidier lobby row and naming.

## Privacy
- **Delete for real.** Deleting a message now wipes its media everywhere and
  makes the deletion final.

## Reliability
- Fewer stuck devices: a device's liveness is no longer tied to group
  membership, so groups recover more cleanly.

## Notes
- Internal: server-federation and a referee microservice were added but stay
  dormant unless a self-hoster chooses to deploy them. No change to the app for
  everyone else.
