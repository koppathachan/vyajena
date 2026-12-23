# Proposal: ios-share-extension

## Why
Android lists Vyajena when another app shares text, a link or a picture. An iPhone does not: the
source of the share extension is in the repo, but no Xcode target builds it. With cards, sharing
a song straight from a music app is the main way in.

## What Changes
- The iOS app gets a `ShareExtension` target, built and signed with the app like
  `NotificationService`. It uses the App Group both already share.
- The extension finds the link, text or picture in all that the other app offers, not only in
  the first item, and joins a title and its link as Android gets them.
- It opens Vyajena on the chat picker. If iOS does not switch apps, it says to open Vyajena, and
  the shared item waits there.
- A waiting item is readable only while the phone is unlocked, is left out of backups, and is
  deleted once taken. After an hour it is no longer offered.
- A share that launches the app waits until the app has opened its data, on Android too. Until
  now it was dropped with "Finish setting up Vyajena to share here".
- The release script signs and checks a third bundle.

Not in this change: sending from inside the share sheet, several pictures at once, videos and
files, and the Mac app.

## Capabilities
### Modified
- `app-ui` (Vyajena is a share target)

## Impact
- iOS project, `ios/ShareExtension/`, `SharedInbox` in `AppDelegate.swift`, release scripts and
  `docs/ci-release.md`; `share_intake.dart`. No core, proto, server or Android native change.
- Apple account: one new app id, `com.purplechaamba.vyajena.ShareExtension`, with the existing App
  Group.
- **Releases:** the next iOS release needs a third App Store profile in the `release`
  environment, or it stops. It must be there before this is merged.
