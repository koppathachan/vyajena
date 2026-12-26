# Tasks

## 1. Sizes and text (first pull request)

- [x] 1.1 `protocol/`: sticker limits (512 px, 512 KB, text length, block sizes), video 384 px, tests
- [x] 1.2 Core: sticker limits for cutouts, imports and copies saved from a message; round an opaque import
- [x] 1.3 Core: blend a text layer over a cutout and over frames; write and read the text block; hostile blocks
- [x] 1.4 Bridge and bindings
- [x] 1.5 App: draw stickers at most 180 points; label with the text
- [x] 1.6 App: the text editor, for one photo, a batch and a video
- [x] 1.7 `docs/architecture-decisions.md`; checks; iOS simulator and Android emulator with Malayalam; pictures

## 2. Sound (second pull request)

- [x] 2.1 iOS and Android: read the sound of the chosen 3 seconds
- [x] 2.2 Core: encode it into the sound block within the cap; read it into the media cache; hostile blocks
- [x] 2.3 App: "Keep sound", speaker mark, tap to hear once, one at a time with voice messages
- [x] 2.4 Docs; checks; both devices; pictures
- [ ] 2.5 On a real phone: listen to it, with music playing, silent switch, older app version
