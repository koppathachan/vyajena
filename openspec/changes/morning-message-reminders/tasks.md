## 1. iOS

- [x] 1.1 Shared `MessageReminders.swift` (steps, schedule, cancel, badge sum) in the Runner and NotificationService targets, with tests in `RunnerTests` (spec: local-notifications/morning-reminders-until-the-app-is-opened, local-notifications/the-app-icon-counts-messages-that-arrive-while-the-app-is-closed)
- [x] 1.2 Extension: badge from the saved unread count plus `queued`; schedule reminders for a wake push only; hand the alert over once, within 2 seconds (spec: both)
- [x] 1.3 App: save the unread count with the badge; request the missing badge permission; schedule for its own background notification; cancel on becoming active, on leaving the front and at 0 unread (spec: both)

## 2. Checks

- [x] 2.1 `RunnerTests` pass on a simulator; `flutter analyze` and `flutter test` pass; `openspec validate morning-message-reminders --strict`

## 3. Verify

- [ ] 3.1 Simulator: the app builds with both targets, and scheduled reminders are cancelled on open
- [ ] 3.2 Owner told: every iPhone user gets the reminders and there is no switch
- [ ] 3.3 Test iPhone with a real push, app closed: red number, a reminder in the window, a locked phone, and none after opening the app
