# Design: bouncy-balls-theme

## D1. Capitals come from the font, and only for the app's own words
Flutter has no text-transform, and upper-casing strings in widgets would change what is copied,
searched and read aloud. The bundled font `BallCaps` therefore maps each lowercase letter to its
capital's shape. The text itself is untouched.

At first every text used it. That was wrong: the owner had meant the app's labels, and messages in
capitals read as people yelling at each other (owner, 2026-12-24). A second family, `BallText`, is
the same typeface with its real small letters, for what people wrote. `tools/fonts/ball-caps.py` builds both (weights 400 and
500) from the published Baloo Chettan 2, with the same line metrics, so no layout moves; the license
has no reserved font name and allows a changed copy under the same license. Letters the font does
not have fall back to the phone's font.

One function in `theme.dart`, `asTyped`, gives a style the typed font, and does nothing in the other
themes or to a style with a font of its own (a polaroid's handwriting). Text fields need no call:
Material writes them in `bodyLarge`, which is the typed font here, while list titles, the other user of
`bodyLarge`, have a style of their own. A line that can hold a person's words is as typed in whole,
whatever it says at the moment, so it does not change font as its text changes. Shown as typed:

- **Chat:** messages, jumbo emoji, mentions, links, captions, quotes, the reply bar, sender names,
  notices that name someone or quote a reason, failed-send reasons, reports, the title, the closed,
  waiting and re-trust lines, the mention picker, the attachment sheet's reason line.
- **Lists:** chat, contact and channel names (`#lobby` too, beside the channels), previews, `about`
  texts, the forward and member pickers.
- **Cards and games:** the card's site and "For …" line, the players, scores, turn and outcome lines.
- **People:** profile name, pet name and `about`, this user's id in the top bar, block, remove,
  re-add, re-invite and admin dialogs.
- **Codes and ids:** invites, link requests, device and server ids, whose case can matter.
- **Everywhere:** text fields, the in-app message banner, snack bars that name someone, and errors, since
  the core's may name a person.

## D2. See-through without blur
Surfaces are translucent fills. Blurring what is behind them redraws the blur on every frame the
balls move, so there is none. Surfaces that open on top of text (menus, sheets, dialogs, snack
bars) are opaque, or the text behind would show through the text on them.

## D3. Contrast is tested against the worst ball
A see-through surface has no single background. The tests blend each surface over the plain page
and over each of the four balls and take the lowest ratio: at least 7:1 for names, messages and
previews, and 4.5:1 for everything else.

## D4. One set of balls, drawn on every page
Each page paints its own background and balls from one shared movement, through the theme's page
transition. A see-through page over another would show both pages' text while it slides in.

## D5. Cost of the drift
The balls move 17 points a second, so 30 steps a second look smooth. A timer steps them, not a
per-frame ticker, so a 120 Hz screen is not redrawn 120 times. The timer runs only while a page
shows the balls, the app is in the foreground and reduce motion is off. Battery use and
smoothness still have to be measured on a real phone (task 5.3).

## D6. Mentions
A message that mentions the reader has a coloured border in the other themes. With no lines, the
bubble is tinted with the mention colour instead.

## D7. One bounce for each row
The owner first asked for still rows with bouncing balls, tried it on a phone and found the list
static, so the whole row bounces. The ball in it moves only with the row and starts its own hops
after it has landed, or the row would seem to bounce twice. Hops at rest are counted in the time
the background balls move, so one switch (reduce motion, background, hidden tab) stops both. The kept theme is read before the
first frame: it used to be applied just after, so the app opened in Arcade, whose whole rows
slide in, and then changed.

## D8. Sounds have names
The phone kept a yes or no for the arcade sound. It now keeps the name of the theme's sound set
(`none`, `arcade`, `bouncy`), which the iOS notification extension and the Android wake turn into
a file or a channel. An Android channel's sound cannot change once made, so the new sound has a
channel of its own. After an update, Android reads the old yes or no until the app next starts.
The server and the push are unchanged. The sounds are made by `tools/sounds/bouncy.py`; the first
send sound kept the arcade one's limits (-30 dBFS, 450 Hz), and on a phone speaker a plain low
tone at that level could not be told from the arcade one. The arcade sound is a square wave, whose
overtones carry; a round tone needs a higher pitch and 4 dB more to sound as loud (A-weighted
-41 dB for both). This change's `arcade-sounds` part builds on the change
of that name, which is archived first.

## D9. No panels round settings
Soap-bubble panels round the cards, fields and settings rows were tried on the owner's phones.
Stacked see-through panels looked like the phone's notification shade and unlike the other tabs,
so they are gone: only messages, fields, cards in a chat, buttons and the tab bar have a surface.

## D10. YOU and ADMIN beside the name
They sat on the avatar's corners in 5-point type, which the owner could not read on a phone. At a
readable size they would hide the avatar, so in every theme they stand after the name, in 11-point
type. The admin green is darker, so its white text has a contrast above 4.5:1.

## D11 Admin actions are balls of one colour
Dark square tiles were the only blocks in this theme and came in as one group. Of a line of balls
and a menu behind one `+` ball, the owner chose the line, in one colour apart from the contacts'.
Violet is not among the four avatar colours or `#lobby`'s red, in the light and the dark palette.
