# Tasks: ios-share-extension

## 1. Extension
- [ ] 1.1 `ShareExtension` target in the Xcode project, embedded in the app.
- [ ] 1.2 Pick a link, text or picture from all attachments; join a title and its link.
- [ ] 1.3 Say "Open Vyajena to finish" when the app does not open.

## 2. App
- [ ] 2.1 `SharedInbox`: file protection, no backup, one hour, deleted with the user's data.

## 3. Release
- [ ] 3.1 Third profile in `ios-ipa.sh`, `release-app.yml`, `release-check.sh` and `docs/release.md`.
- [ ] 3.2 Owner: app id and App Store profile, stored as `IOS_SHARE_PROFILE_B64`.

## 4. Checks
- [ ] 4.1 Release file tests cover the target and its entitlements.
- [ ] 4.2 Simulator: a link, text and a picture arrive; the link opens New card for a channel.
- [ ] 4.3 iPhone: a song shared from a music app becomes a card; also with Vyajena closed.
