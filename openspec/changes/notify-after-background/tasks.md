# Tasks

## 1. App
- [x] 1.1 `NotificationService`: from `inactive`/`paused` until resume, a message
  from others (or one in the 2 s before leaving) marks its chat; debounced, post
  when that chat is in the summary (design D1).
- [x] 1.2 iOS: read the summary only while the core runs.

## 2. iOS native
- [x] 2.1 `AppDelegate` `showNotifications` posts one local notification.

## 3. Tests and checks
- [x] 3.1 Dart tests: a message after pause notifies; own/muted/read (no growth)
  does not; resume stops it; a burst posts once; iOS with the core stopped reads
  nothing.
- [x] 3.2 `flutter analyze`, `flutter test`, both OpenSpec versions validate.
- [x] 3.3 Emulator: background, message within the stop window → notification.
- [x] 3.4a iOS Simulator check (design D6).
- [ ] 3.4 Real-iPhone check by the owner (TestFlight).
