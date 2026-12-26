# Proposal: save-resend-media

## Why

A photo or video taken in the app is sent and then stuck in that one chat. It is not in the
phone's gallery, and Forward works for text only, so sending it to someone else means taking
it again. The owner asked for both on 2026-12-26.

What happens today: the app keeps a private copy of every picture and clip it sent (at least
7 days, inside a 256 MB cache). The full-screen viewer only shows it. The long-press menu can
resend an own picture or video, but only into the same chat.

## What Changes

- **Forward** also works for photos, videos and stickers. It opens the chat picker that text
  already uses, and sends a new message to the chosen chat.
- **Save to gallery** puts a photo or video in the phone's gallery, on iOS and Android.
- Both are in the long-press menu and at the top of the full-screen viewer.
- Media that is not downloaded yet is downloaded first. Expired or deleted media offers
  neither.
- The phone is asked for permission only on the first Save: add-only on iOS, none on
  Android 10 and later.

No `.proto` file, server or database change. Older app versions receive an ordinary photo or
video.

Not in this change: forwarding voice messages and cards, forwarding to several chats at once,
saving on the Mac, and exporting from the sticker library.

## Open decisions for the owner

1. **Is a photo or video from the in-app camera saved to the gallery automatically?**
   Recommended: no, only on a tap. A saved copy leaves the encrypted app, other apps can read
   it, and the phone may back it up to a cloud.
2. **Do Save and Forward also work on media received from others?** Recommended: yes for
   both. It is what people expect, and a screenshot can do the same.

## Capabilities

### Modified Capabilities

- `app-ui`: Save to gallery, Forward for media, and the rule on where decrypted media may go.
- `client-runtime`: the core forwards media, and makes a gallery copy of a picture.
- `app-release`: the permissions the app declares.

## Impact

- Device core, bridge and app (`app/lib/chat/`, one native file per platform). App release
  only.
- One invariant gets an exception: decrypted media may leave the app when the user taps Save.
  `openspec/config.yaml` and `docs/architecture-decisions.md` say so in this change.
