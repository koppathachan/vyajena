# Share extension (iOS)

Lists Vyajena in other apps' share sheets for a link, text or one picture. It is
the Xcode target `ShareExtension`, built and signed with the app.

```
share sheet → ShareViewController → App Group (SharedFolder) → vyajena-share://shared
  → SharedInbox.drain (AppDelegate.swift) → ShareIntake (Dart) → chat picker → core
```

- The extension holds **no key** and has no keychain group: it hands over the raw
  item, and the app encrypts and sends.
- iOS has no supported call for a share extension to open its app. When the open
  fails, the sheet says "Open Vyajena to finish" and the app takes the item the
  next time it comes to the front.
- The App Group id is in `SharedFolder.swift` and in the entitlements of the app
  and the extension; the URL scheme is in `ShareViewController.swift` and
  `Runner/Info.plist`.

## Signing

- **On a phone:** Xcode's automatic signing registers
  `com.purplechaamba.vyajena.ShareExtension` and makes its profile.
- **Release:** CI needs that id's App Store profile as `IOS_SHARE_PROFILE_B64`
  (the owner's private runbook).
