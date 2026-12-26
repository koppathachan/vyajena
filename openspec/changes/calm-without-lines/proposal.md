# Calm without lines

## Why
The owner wants a theme with nothing to distract: no borders, only colours. Calm is meant to be that
theme, but it draws a thin line round every box, uses a typewriter font at 13 points, and some
things in it still move by themselves. The owner chose this look from three mockups and answered
each open question (2026-12-26).

## What Changes
- **Calm is redrawn; it keeps its name and its place in the list.** A phone on Calm gets the new
  look with the update. Arcade stays the default; Arcade and Bouncy Balls do not change.
- No borders, dividers, outlines or shadows. Areas differ by fill only.
- Warm paper colours with one brown accent, light and dark, in place of teal.
- Others' messages have no bubble; one's own have a fill.
- The phone's own font, with messages at 16 points instead of 13.
- Nothing moves by itself: pets hold one pose, a DM's row stays on the last message, rows do not
  slide in, the connection icon does not pulse, and a video sticker plays once when tapped.
- Avatars share one quiet colour. Pet reactions stay in full colour.
- Selected, focused and failed things get a strong fill, and an icon, shape or word, so nothing is
  told by hue alone.
- Calm stays silent.

## Open decisions
None of the architecture document's open decisions are touched.

## Impact
- Specs: `app-ui` (`Theme choice` changed; `Calm look`, `Calm stillness` and
  `Calm states without lines` added).
- App only: no `.proto` file, server, core or bridge change, no new package and no new font file.
- Builds on `bouncy-balls-theme`, whose version of `Theme choice` this change edits: that change is
  archived first.
