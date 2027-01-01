# Lavender and Arcade Max

## Why

The owner finds that the Arcade theme does not look like an arcade: "its more flintstones than
arcade". It mixes two ideas, hand-drawn crooked boxes and pixel headings. They become two themes, each
true to its own idea.

## What Changes

- **A Lavender dream**, a new theme and the default: lavender on a cream page, titles in handwriting, the
  phone's own font for text, and every line the app draws drawn by hand, thicker in places and a little tilted. No pixel font. Texts sent in a row share one box.
- **Arcade Max**, a new theme, always dark: an arcade cabinet in fighting-game colours. Deep blue screen, orange ruled lines, gold pixel
  titles, a few strong colours, counters with two digits. A pixel fire at the bottom, a glowing chain that rocks under the
  header, a power ball when a message is sent, icons that go round. A switch stops fire and chain.
- The old Arcade look is gone. Whoever used it, by choice or because they never chose, sees A Lavender
  dream after the update. Nothing is asked and nothing is converted.
- The Vyrds board does not change: it looks the same in every theme, as today.
- `If you have ADHD` and Bouncy Balls do not change.
- No new package and no new font file: the handwriting (Caveat) and the pixel font (Press Start 2P), both
  SIL OFL 1.1, are already in the app.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `app-ui`: Theme choice, Arcade look, Arcade motion, Hand-drawn lines, Irregular boxes and Compact message
  runs change; A Lavender dream look, One box for texts in a row, Arcade fire, Arcade chain and Arcade power ball are new.
- `arcade-sounds`: both new themes play the sounds Arcade played.

## Impact

- `app/lib/app/`: `arcade/tokens.dart`, `arcade/app_theme.dart`, `arcade/cabinet.dart` (new), `theme.dart`,
  `theme_mode.dart`, and the widgets that draw a line of their own.
- No `.proto` file, no core, server or native code. Nothing new is stored or sent.
- Open decisions it resolves: both looks, the two names, the default and what today's users see (owner,
  2027-01-01).
