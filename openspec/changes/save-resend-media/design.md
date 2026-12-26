# Design: save-resend-media

```mermaid
flowchart LR
  M[Photo or video in a chat] -->|Forward| P[Chat picker] --> C[Core: fresh key and blob] --> O[Other chat]
  M -->|Save to gallery| E[Core: JPEG, PNG or MP4] --> N[Native: ask once, add] --> G[(Gallery)]
```

## D1. Forward is one core call
`forward_media(id, chat)` takes the stored message and the target chat. It reads the picture
or clip from the cache, or downloads it, and queues it like any other send, with a **fresh
blob id, key and `msg_id`**. A blob belongs to one group on the server, so the old one cannot
be reused, and a shared key would link the two chats. Nothing is encoded again, and the bytes
do not pass through Dart.

The caption goes along. Mentions and the reply quote do not, as for text. Nothing marks the
message as forwarded, as for text.

A clip over the server's size limit now in force is refused, as a resend is.

## D2. The core makes the gallery copy of a picture
The app stores WebP, which some gallery apps do not show well. `gallery_image(id)` returns a
JPEG, or a PNG when the picture has transparency (a sticker). The core owns image transforms,
so neither Dart nor the native side converts anything. A clip is already H.264/MP4 and is
handed over as its file path.

## D3. Own native code, no new package
Saving is one call per platform, on its own channel, `chat.vyajena/gallery`:

| | How | Permission |
|---|---|---|
| iOS 15+ | `PHAssetCreationRequest` | add-only (`NSPhotoLibraryAddUsageDescription`) |
| Android 10+ | `MediaStore`, in `Pictures/Vyajena` and `Movies/Vyajena` | none |
| Android 7 to 9 | the same folders | `WRITE_EXTERNAL_STORAGE`, `maxSdkVersion=28` |

Add-only means the app can never read the user's photos. The Mac has no Save.

## D4. Denied
A refusal shows "Allow photo access in Settings to save" with a button that opens the app's
settings. Nothing is retried by itself. Any other failure says that the photo or video could
not be saved. On Android a half-written entry is removed.

## D5. Deleted, expired and not downloaded
- **Not downloaded:** Save and Forward download it first, then go on. Offline shows the usual
  error.
- **Expired** and no longer on the device: neither is offered. The core's answer also marks
  the bubble expired.
- **Deleted:** the tombstone offers neither. The core checks the message again after a
  download and just before it queues, so a delete that arrives meanwhile wins.
- A copy already saved or forwarded stays. A delete never reached outside its own message.

## D6. Where the invariant changes
"Decrypted pictures reach Dart only to be shown" gets one exception: when the user taps Save,
the app hands that one picture or clip to the phone's gallery. A photo or
video saved by the setting (D7) never was a message: it goes from the camera to the gallery.

## D7. The setting saves at capture
With the setting on, the camera's file goes to the gallery as soon as it is taken, before the
app shrinks a clip or sends anything. So the gallery gets the better copy, and a photo the user
decides not to send is kept too, as with the phone's own camera. Only the chat's camera does
this: gallery picks and received media never do.

It is one yes/no per device, kept in the small key-value store that already holds the theme.
Turning it on asks for permission at once, and a refusal leaves it off. If saving fails later,
the app says so and the photo can still be sent.
