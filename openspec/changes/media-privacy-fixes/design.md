# Design: media-privacy-fixes

```mermaid
flowchart LR
  A[Camera or picker file] -->|bytes read, cancelled or failed| X[Deleted]
  L[Left by an old version or a crash] -->|app starts| X
  D[Download] --> K[Cached] --> Q{Message still there?}
  Q -->|yes| S[Shown]
  Q -->|deleted meanwhile| W[Wiped]
```

## D1. Plain files from the camera and the pickers

The app only needs the bytes, so the file goes as soon as they are read. Sending, cancelling
in the tray and failing later no longer matter: there is no file by then. Until a send the
photo is in memory only.

What is deleted, and when:

| File | When |
|---|---|
| Photo from the camera; photo picked for a chat | after reading it |
| Recorded or picked clip | after the native plugin is done or failed |
| The iPhone camera's own `.MOV`, which `image_picker` copies and leaves | when the camera closes |
| The file an Android camera fills, which `image_picker` leaves when the user backs out | when the camera closes |
| The normalized clip | after reading it; the native side deletes it when it fails |
| Photos for several stickers, which may be read twice | when the review screen closes |
| The full-size photo an Android gallery pick keeps beside its `scaled_` copy | with the scaled one |
| Anything an older version or a crash left | at the next start |

The clean-up at start goes by the names the plugins use, only at the top of the app's own
temporary folders, so other files there stay. It runs at every start, not once: a crash can
leave a file at any time, and listing two small folders is cheap.

On the Mac a picker hands over the user's own file, so nothing is deleted there.

## D2. A delete during a download

The order was: read the message, download, write the cache. A delete in between wiped nothing,
because nothing was cached yet, and the download then wrote the plain file. A test with a slow
relay showed it for a video, opened and forwarded.

Now the core writes, then reads the message again. A delete replaces the message first and
wipes the cache second, so one of the two always sees the other. The download then fails with
`NoSuchMessage`, and a forward or a gallery copy that waits for it sends or saves nothing.

- **Expiry during a download:** no fault. The server answers `NOT_FOUND`, so there are no bytes
  to keep. One that expires after the server answered is an ordinary download.
- **After the download:** a forward that is already queued, and a file already handed to the
  gallery, are copies of their own (`save-resend-media`, D5).
- **Copies from earlier versions:** a file left by this fault stays until the 256 MB cache
  evicts it or the device is reset. It cannot be told from other cached media without reading
  every stored message.

## D3. What saving a video sticker should give: open, for the owner

A video sticker is one animated WebP, at most 384 px, 3 s and 36 frames, with transparent
corners. Its sound, if any, is OGG/Opus in a block of the same file that only the core reads.

| | Looks and sounds | Work | Cost |
|---|---|---|---|
| **MP4 with sound (recommended)** | moves, sound; corners get a plain colour | the core opens the WebP and the Opus; each phone's own encoder writes H.264 and AAC, new code on iOS and Android | no new package; the native exception for video in `openspec/config.yaml` must grow from normalizing to making a clip |
| GIF | moves, no sound; 256 colours, hard edges | the core alone | small; sound is lost |
| The WebP itself | depends on the gallery app; no sound | smallest | many galleries show it still |
| Still picture (now) | first frame, transparent | none | none |

The first needs an encoder on both platforms and a change to an invariant, so it is not part of
this change. Until the owner decides, the menu says **Save as a still picture** and the
confirmation says so too.

The app knows the kind from the sticker's shape, which it has before the download. A small
square photo sticker gets the same words, which are true for it as well.

## D4. The time under a sticker

A sticker lies on the page with no bubble, so the bubble's text colour is the wrong one.
Stickers now keep the page's colours, as cards do, and neither fades its time: faded, it was
under 4.5:1 on the page. In a bubble nothing changes.
