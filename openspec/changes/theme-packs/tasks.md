# Tasks: theme-packs

## 1. Safety net
- [x] 1.1 Pictures of the main screens in every theme, light and dark, with the clock standing still, and a command that
  compares two sets

## 2. Packs
- [x] 2.1 The pack's data file, its reader and its checks, with tests for each reason to refuse
- [x] 2.2 `packs.json`: order, on and off; the fallback; the kept id; the background wake's sound
- [x] 2.3 The four themes as packs; tests check each one

## 3. Parts
- [x] 3.1 Boxes, fonts and sizes: `theme.dart` takes them from the pack
- [x] 3.2 Backdrop, bar edge, tabs and actions
- [x] 3.3 Icons, rows, sent and received messages, pets, counters
- [x] 3.4 The other widgets in `chat/`, `shell/`, `pet/`, `profile/`, `push/`
- [x] 3.5 `members/` and `admin/`
- [x] 3.6 The old flags and the theme enum are gone; the test that keeps them out
- [x] 3.7 Sounds in each pack's folder, also for notifications on iPhone and Android (D9)

## 4. Checks
- [x] 4.1 Pictures equal to those of 1.1 in every theme
- [x] 4.2 `openspec validate --strict`, `flutter analyze`, `flutter test`
- [x] 4.3 A simulator run through all four themes, shown to the owner
