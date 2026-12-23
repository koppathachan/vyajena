# Design: ios-share-extension

## D1 The extension only hands over
```mermaid
sequenceDiagram
  participant M as Music app
  participant E as Share extension
  participant G as App Group
  participant A as Vyajena
  M->>E: link, text or picture
  E->>G: the raw item
  E->>A: open vyajena-share://shared
  A->>G: read and delete
  A->>A: chat picker, New card or send, through the core
```
It has the App Group and no keychain group, so it cannot read a key.

Rejected: choosing the chat and sending inside the share sheet. It would need the core, its keys
and the message store in a second process, next to an app that may have them open.

## D2 The target is written into the project file
It is added with the `xcodeproj` library, copying `NotificationService`'s settings: automatic
signing, the same team and the same iOS version. The owner has no Xcode steps to follow. The one
difference is `APPLICATION_EXTENSION_API_ONLY`, which must be off for D3.

## D3 Opening the app
iOS has no supported call for a share extension to open its app. Walking up to `UIApplication` and
calling `open` is what other apps do; Apple may stop it, or object in review. So the feature must
not depend on it: when the open fails, the sheet says "Open Vyajena to finish", and the app takes
the item the next time it comes to the front, as it does already.

## D4 What is picked from a share
Apps offer the same thing in several forms, spread over several attachments. The order is: a web
link, with the text beside it as its title; then text; then a picture. This gives the "title,
then link" text that Android receives, which the New card screen already understands. A picture is
copied as a file, not loaded, because an extension has little memory.

## D5 The waiting item
It is what the user chose to share, not a message, but it is still private. It is written with
complete file protection to the App Group's caches, which backups leave out. It is deleted when
taken, when older than an hour, when a newer share replaces it, and when the user's data is wiped.

## D6 Release
The app export needs one App Store profile for each bundle. `ios-ipa.sh` gets
`IOS_SHARE_PROFILE_B64` beside the other two and checks that the extension has the App Group and no
keychain group.
