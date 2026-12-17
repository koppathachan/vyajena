## 1. Server: queued count in the APNs wake

- [x] 1.1 Count a device's queued notifiable `APPLICATION` entries; pass the count to `PushProvider::wake`
- [x] 1.2 APNs payload carries `queued`; allow-list admits it on APNs only; FCM unchanged (spec: message-delivery/wake-push-payload-is-content-free-and-metadata-minimal)
- [x] 1.3 Update `docs/architecture-decisions.md` and `openspec/config.yaml` context for the invariant change

## 2. Core

- [x] 2.1 Migration 0027 `messages.quiet` + backfill; `unread_in` uses the rule (spec: local-notifications/one-unread-rule)
- [x] 2.2 `Chat::counts_in_total`; summary totals use it; bridge `ChatSummary.counts_in_total` (spec: local-notifications/one-unread-rule)
- [x] 2.3 Engine records the last move; core and bridge `GameView.last_move` (spec: app-ui/last-move-blinks-in-the-movers-colour)
- [x] 2.4 Regenerate Flutter bindings
- [x] 2.5 A game counts one unread while it waits on the user; every game event is quiet (migration 0028) (spec: local-notifications/one-unread-rule)

## 3. App

- [x] 3.1 NSE: "N new messages" from `queued`; sound from `notificationSound` (spec: message-delivery/wake-push-payload-is-content-free-and-metadata-minimal)
- [x] 3.2 In-app cue waits for catch-up (spec: app-ui/in-app-cue-only-for-live-messages)
- [x] 3.3 DM total uses `countsInTotal`; badge refreshes on every change (spec: local-notifications/one-unread-rule)
- [x] 3.4 Last line blinks in the mover's colour (spec: app-ui/last-move-blinks-in-the-movers-colour)
- [x] 3.5 "La Pipopipette" in the UI (spec: app-ui/the-game-is-named-la-pipopipette)
- [x] 3.6 Picture viewer dismiss in `onInteractionEnd` (spec: app-ui/a-zoomed-picture-pans-freely)
- [x] 3.7 Closed group menu (spec: app-ui/a-closed-group-offers-no-admin-actions)
- [x] 3.8 Resign moves to the game menu with a confirm (spec: app-ui/resign-sits-behind-the-game-menu-and-a-confirm)

## 4. Verify

- [x] 4.1 cargo test/clippy/fmt, buf lint, flutter analyze/test, `openspec validate notification-fixes --strict`
- [ ] 4.2 On device (Pixel 7, iPhone 12 mini): closed-app push text and sound, no banner replay, counts, blink, viewer, closed group
