# Tasks

## 1. Core

- [x] 1.1 `protocol/`: the limits (D3) with tests
- [x] 1.2 Encoder: frames to animated WebP, round corners, size cap, ThumbHash of the first frame
- [x] 1.3 `send_video_sticker_in` and `save_video_sticker`, end to end against the real server: send, save, send again, save a received one
- [x] 1.4 Bridge functions and regenerated bindings

## 2. App

- [x] 2.1 iOS: read frames
- [x] 2.2 Android: read frames
- [x] 2.3 "From a video": pick, choose the 3 seconds, preview, send or save
- [x] 2.4 Still pictures in the tray and "Your stickers"; plays in the chat; still with reduce motion

## 3. Finish

- [x] 3.1 `docs/architecture-decisions.md`
- [x] 3.2 Rust and Flutter checks, `openspec validate video-stickers --strict`
- [x] 3.3 On an iOS simulator and an Android emulator: make, send, save, send again; 10 sent, 6 on screen; pictures (receiving: 1.3)
