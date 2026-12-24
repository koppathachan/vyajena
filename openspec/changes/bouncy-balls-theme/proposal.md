# Bouncy Balls theme

## Why
The two themes spend much of a phone screen on bars, borders and padding. The owner wants a
playful third theme that also saves space: no lines, see-through surfaces, round shapes,
moving balls, and very readable text. The owner approved the mockup and chose the font.

## What Changes
- A third theme, **Bouncy Balls**, beside Arcade and Calm, in light and dark.
- No borders or lines; bubbles, fields and buttons are round and see-through, and four large
  soft balls drift slowly behind every screen.
- A 40-point top bar, 50-point chat rows, and a floating round tab bar the lists run under.
- Avatars are glossy balls. They hop while a chat is unread, now and then otherwise, and when touched; whole rows bounce in.
- The app's own words are shown in capitals in Baloo Chettan 2; what people wrote is shown as typed,
  in the same typeface.
- A message's bubble bounces when it is sent or arrives.
- Its own soft bouncing-ball sounds: sending, receiving, game moves, and message notifications
  on iPhone and Android, also while the app is closed.
- The Appearance screen lists the themes, and Auto, Light and Dark, instead of side-by-side
  segments: three theme names no longer fit across a phone.
- Everything stands still under the phone's reduce-motion setting.

Arcade stays the default. Arcade and Calm do not change.

## Impact
- Specs: `app-ui` (Theme choice changed; Bouncy Balls look and Bouncy Balls motion added);
  `app-shell` (Contacts tab: readable labels beside the name);
  `arcade-sounds` (sounds follow the theme, one Android channel for each sound).
- App only: no server, protocol, core or bridge change, and no new package.
- Four bundled font files (SIL OFL) and two sounds (self-made, CC0).
