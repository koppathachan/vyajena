# Tasks: theme-packs

## 1. Safety net
- [ ] 1.1 Pictures of the main screens in every theme, light and dark, with the clock standing still, and a command that
  compares two sets

## 2. Packs
- [ ] 2.1 The pack's data file, its reader and its checks, with tests for each reason to refuse
- [ ] 2.2 `packs.json`: order, on and off; the fallback; the kept id; the background wake's sound
- [ ] 2.3 The four themes as packs; tests check each one

## 3. Parts
- [ ] 3.1 Boxes, fonts and sizes: `theme.dart` takes them from the pack
- [ ] 3.2 Backdrop, bar edge, tabs and actions
- [ ] 3.3 Icons, rows, sent and received messages, pets, counters, cards
- [ ] 3.4 The other widgets in `chat/`, `shell/`, `pet/`, `profile/`, `push/`
- [ ] 3.5 `members/` and `admin/`, after the open pull request that changes them is merged
- [ ] 3.6 The old flags and the theme enum are gone; the test that keeps them out

## 4. Checks
- [ ] 4.1 Pictures equal to those of 1.1 in every theme
- [ ] 4.2 `openspec validate --strict`, `flutter analyze`, `flutter test`
- [ ] 4.3 A simulator run through all four themes, shown to the owner
