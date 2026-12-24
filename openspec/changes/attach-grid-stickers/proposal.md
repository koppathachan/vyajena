## Why

The attach menu is a long list with two confusing sticker entries: "Sticker" makes one,
"Stickers" opens the saved ones. Making many stickers means going through it once per
photo. The owner approved these three changes for the coming release (2026-12-24).

## What Changes

- **Grid.** The attach menu shows icon tiles with a short label instead of a list.
- **One "Stickers" tile.** It opens the saved stickers, with "New" at the top. The
  separate "Sticker" tile is gone.
- **Many at once.** "New" takes one photo or several. One opens the preview as before.
  Several are cut out one after another on a review screen, where the user unticks bad
  ones and saves the rest in one tap.
- **No dead ends.** "New" and "Cut the subject out" are offered only where the device can
  cut out now. Android used to say yes always, and then fail after the photo was picked.

No `.proto` file, server or database change.

## Open decisions for the owner

None. Left for a later change, with its own design: syncing saved stickers across a user's
own devices, and sharing a set of stickers into a chat.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `app-shell`: the attachment sheet is a grid.
- `app-ui`: one Stickers entry, "New" in the tray, several stickers at once, and import
  without a cutout where the device has none.

## Impact

`app/lib/chat/` (composer, sticker screens, picture picker) and the Android sticker
plugin's availability check.
