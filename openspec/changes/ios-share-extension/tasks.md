# Tasks: ios-share-extension

## 1. Extension
- [x] 1.1 `ShareExtension` target in the Xcode project, embedded in the app.
- [x] 1.2 Pick a link, text or picture from all attachments; join a title and its link.
- [x] 1.3 Say "Open Vyajena to finish" when the app does not open.

## 2. App
- [x] 2.1 `SharedInbox`: file protection, no backup, one hour.
- [x] 2.2 `ShareIntake`: a share that launches the app waits for the core.

## 3. Release
- [x] 3.1 Third profile in `ios-ipa.sh`, `release-app.yml`, `release-check.sh` and `docs/ci-release.md`.
- [ ] 3.2 Owner: app id and App Store profile, stored as `IOS_SHARE_PROFILE_B64`.

## 4. Checks
- [x] 4.1 Release file tests cover the target and its entitlements.
- [x] 4.2 Simulator: a link, text and a picture arrive; the link opens New card for a channel.
- [x] 4.3 iPhone: a song shared from a music app becomes a card.
- [ ] 4.4 iPhone: the same with Vyajena closed (passes in the simulator).
