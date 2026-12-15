# Release notes — 1.12.0

Cumulative "what's new" since the last public App Store release. Many builds
shipped to internal testing between then and now; this gathers the user-facing
changes so store reviewers and users see the whole span.

## Games
- **Play games inside a chat.** New **La Pipopipette** (dots and boxes): take
  turns drawing lines, close a box to score, most boxes wins.
- **Game rooms.** An admin can create a dedicated game group once and play many
  games in it, alongside normal groups and DMs.
- **A proper game-over moment** — a first-person **You win / You lose / Tie**
  with the final score, plus a notification when a game you were in ends.

## Messaging & media
- **Copy, forward and share** messages, including to other apps via the OS share
  sheet.
- **In-app camera** for photos with multi-select, and a media compose tray with
  **video captions**.
- **Delete for real.** Deleting a message now wipes its media everywhere and
  makes the deletion final.
- **Stickers.** A device-local sticker library you import yourself.
- **Voice replies.**

## Notifications
- **Read clears notifications.** Opening a chat now dismisses its unread-message
  notifications — no need to send first.
- **More reliable message notifications**, including catching up on messages that
  arrive just as you leave the app.
- **Quieter, smarter wakes** — background wakes no longer surface as empty
  "notification, no message" alerts.

## Your account & devices
- **In-app account deletion** (self-service).
- **Your devices** screen — see and revoke your own devices.
- **Device logout and re-onboarding**, and your devices converge on a shared
  presence/status.
- **History backfill.** A newly added device syncs past conversations over an
  end-to-end-encrypted peer-to-peer backfill.
- **Verified-identity badges** (from the invite, and from a shared-secret check).

## Look & feel
- **Refreshed Chats / Contacts / conversation layout** and a distinctive visual
  theme, with record haptics and optional arcade send/notification sounds.
- **See a contact's "about"** on their profile and under their name in lists.
- **Activity pet** — a little companion on your profile with a gentle,
  a-few-times-a-day feeding rhythm.
- **Faster chat list**, quick even on first load.

## Stability & fixes
- **iOS:** fixed a crash when the phone locks, and video audio that could be
  silenced; the local store is now lock-safe.
- **Android:** video no longer records sideways, and audio in iPhone-made clips
  is kept.
- Wedged devices recover across all your groups.

## Notes
- Internal: referee microservice crates were added but stay dormant unless a
  self-hoster chooses to deploy them. No change to the app for everyone else.
