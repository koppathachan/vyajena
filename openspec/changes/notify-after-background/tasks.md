# Tasks

## 1. App
- [x] 1.1 `NotificationService`: on pause note unread counts and watch message
  events; on resume stop; after a message (debounced) post when a count grew.
- [x] 1.2 iOS: read the summary only while the core runs.

## 2. iOS native
- [x] 2.1 `AppDelegate` `showNotifications` posts one local notification.

## 3. Tests and checks
- [x] 3.1 Dart tests: a message after pause notifies; own/muted/read (no growth)
  does not; resume stops it; a burst posts once; iOS with the core stopped reads
  nothing.
- [x] 3.2 `flutter analyze`, `flutter test`, both OpenSpec versions validate.
- [ ] 3.3 Emulator: background, message within the stop window → notification.
- [ ] 3.4 iOS build compiles (CI dry run); real-iPhone check by the owner.
