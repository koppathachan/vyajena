# Tasks

## 1. Core

- [ ] 1.1 `protocol/`: the limits (D3) with tests
- [ ] 1.2 Encoder: frames to animated WebP, round corners, size cap, ThumbHash of the first frame
- [ ] 1.3 `send_video_sticker_in` and `save_video_sticker`, end to end against the real server: send, save, send again, save a received one, forward
- [ ] 1.4 Bridge functions and regenerated bindings

## 2. App

- [ ] 2.1 iOS: read frames
- [ ] 2.2 Android: read frames
- [ ] 2.3 "From a video": pick, choose the 3 seconds, preview, send or save
- [ ] 2.4 Still pictures in the tray and "Your stickers"; plays in the chat; still with reduce motion

## 3. Finish

- [ ] 3.1 `docs/architecture-decisions.md` and README
- [ ] 3.2 Rust and Flutter checks, `openspec validate video-stickers --strict`
- [ ] 3.3 On an iOS simulator and an Android emulator: make, send, receive, save; 10 on screen; pictures
