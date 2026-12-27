## 1. iOS

- [x] 1.1 Shared `UnreadBadge.swift` (saved unread count, badge sum) in the Runner and NotificationService targets, with tests in `RunnerTests` (spec: local-notifications/the-app-icon-counts-messages-that-arrive-while-the-app-is-closed)
- [x] 1.2 Extension: badge from the saved unread count plus `queued`, for a wake push only (spec: same)
- [x] 1.3 App: save the unread count with the badge; request the missing badge permission (spec: same)

## 2. Checks

- [x] 2.1 `RunnerTests` pass on a simulator; `openspec validate closed-app-badge --strict`

## 3. Verify

- [x] 3.1 Test iPhone with a real push, app closed: red number seen (2026-12-27, an earlier build of this branch with the same badge code)
