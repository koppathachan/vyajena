# Tasks: attach-grid-stickers

## 1. Grid
- [ ] 1.1 Icon tiles in the attachment sheet, same keys and conditions; tests
  `// spec: app-shell/attachment-grid` in every theme, narrow, wide, large text, semantics.

## 2. One Stickers entry
- [ ] 2.1 Tray with "New", empty state, no "New" without a cutout; one-photo flow from
  "New". Tests `// spec: app-ui/send-a-saved-sticker`, `// spec: app-ui/create-a-sticker`.
- [ ] 2.2 Import offers the cutout only where there is one; Android availability check.
  Tests `// spec: app-ui/import-a-sticker`.

## 3. Several at once
- [ ] 3.1 The batch: one at a time, failures, stop, held memory, duplicates, full library.
  Fast tests `// spec: app-ui/make-several-stickers-at-once`.
- [ ] 3.2 The review screen and its flow from "New" back to the tray; widget tests.

## 4. Checks
- [ ] 4.1 `flutter analyze`, `flutter test`, `openspec validate --strict`.
- [ ] 4.2 Look at the grid, tray and review screen in a simulator.
- [ ] 4.3 Real cutouts from several photos on an iPhone and an Android phone.
