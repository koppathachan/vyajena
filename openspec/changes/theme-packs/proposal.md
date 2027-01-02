# Theme packs

## Why

The owner wants to turn themes off, sell them and download only the ones a phone needs (owner,
2027-01-02). Today that is not possible. The four themes are an enum in the app, and about 180 places ask
which theme is on ("is this Bouncy?") and then draw something of their own. A fifth theme means changing
those places again.

## What Changes

- A theme becomes a **theme pack**: a folder with one data file and its sounds. It holds
  colours, sizes and, for each place of the app, the name of the **part** that draws it.
- The **parts** (fire, chain, push buttons, balls, hand-drawn lines, power ball and so on) stay in the app, each under
  a neutral name. Any pack can use any part. No widget asks which theme is on.
- The app lists the packs it has. A pack can be **turned off** in one file of the build; whoever used it sees
  A Lavender dream.
- The four themes are moved into packs and look exactly as before, checked by comparing pictures.
- **Not in this change**: selling, downloading, and turning a pack off without a new app version. `design.md` D8
  says what this change prepares and which decisions they still need.

States this change adds that can wait, run or fail: none. A pack that cannot be read is left out, and the app opens
in A Lavender dream.

## Capabilities

### New Capabilities

- `theme-packs`: what a pack holds, the parts it names, which packs are offered, and the fallback.

### Modified Capabilities

None. `app-ui` and `arcade-sounds` keep describing how the four themes look and sound.

## Impact

- `app/assets/themes/` (new), `app/lib/app/` (the tokens, the theme, the kept choice and the parts), and every
  widget that asks for a theme today, among them some in `members/`, `shell/`, `chat/` and `admin/`.
- No `.proto` file, no core or server code. Native code only for the notification's sound (D9). Nothing is sent, and no connection is opened.
- Open decisions it resolves: a theme is data, parts are code (owner, 2027-01-02).
- The cartridge card and the faster power ball for Arcade Max are the first use of it: a new part and a number in a
  pack (`lavender-and-arcade-max` D18, D19). They and the separate bubbles in A Lavender dream (D16 there) are the only changes one sees.
