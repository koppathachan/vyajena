# Design: theme-packs

## D1. Data in the pack, code in the app
Apple (App Review 2.5.2) and Google (Device and Network Abuse) do not let an app download code that changes it.
Colours, numbers, fonts, sounds and pictures are data. So a pack never holds code, scripts or expressions: it names
parts the app already has. A really new effect needs an app update; a new mix of the effects we have does not.

```mermaid
flowchart LR
  F["assets/themes/arcadeMax/theme.json"] --> R[read and check]
  R -->|good| P[ThemePack]
  R -->|bad or too new| X[left out]
  L["assets/themes/packs.json: order, on or off"] --> O[packs offered]
  P --> O
  O --> T[tokens in the theme]
  T --> W["widget: what does the pack say for this place?"]
  W --> D[part: fire, chain, balls, ...]
```

## D2. The places and their parts
Each place is a Dart enum, and each of its values a part. A pack gives one value for each place. First list, from the checks in
the code today; it may grow while the themes are moved, and then this table is updated.

| Place | Parts | Lavender | Arcade Max | Calm | Bouncy |
|---|---|---|---|---|---|
| `boxes` | sketch, ruled, filled, round | sketch | ruled | filled | round |
| `backdrop` | none, fire, balls | none | fire | none | balls |
| `barEdge` | sketch, chain, none | sketch | chain | none | none |
| `tabs` | bar, pushButtons, filled, balls | bar | pushButtons | filled | balls |
| `actions` | material, pushButton, ball | material | pushButton | material | ball |
| `icons` | bob, burn, still, pop | bob | burn | still | pop |
| `rows` | slide, none, bounce | slide | slide | none | bounce |
| `sent` | none, powerBall, bounce | none | powerBall | none | bounce |
| `received` | none, slide, bounce | none | slide | none | bounce |

On or off: `askew`, `joinsTexts`, `petsWalk`, `movesByItself`. Numbers: corner radius, line width, bar height, shadow, the
least digits of a counter, and how long a sent message's motion takes. Fonts: title, label, body and what people wrote, and a
table of text styles that name a font, a size, a weight and a colour. Colours: those of today's token set; the strong
colours for people, which a pack may leave out; and the fills that `filled` boxes need in place of lines.

The card of a song or a video gets a place of its own when it gets a second look; with one look there is nothing to choose.

## D3. No question about the theme
A widget asks for the place (`look.tabs`), never for the theme. The flags `cabinet`, `bouncy`, `calm`, `handwritten` and
`lineless` go away. A test reads `app/lib` and fails on a theme's id outside the kept-choice code, so they do not come back.

## D4. Ids stay
A pack's id is the word kept today under `app-theme`: `lavender`, `arcadeMax`, `calm`, `bouncy`. Nothing is converted.
`arcade` stays forbidden (lavender-and-arcade-max D2). The phone keeps the chosen id also when its pack is off, so the
choice comes back if the pack does.

## D5. A pack is checked before it is offered
Checked: every required field is there and no unknown one, every part, font and sound set is known, numbers are in range,
and text has a contrast of 4.5:1, also over the fire or the balls of its backdrop. Each pack says its `format`; the app leaves out one that is newer than it knows. A
pack that fails is left out whole, never half-drawn. A Lavender dream is built in, must pass, and cannot be off; tests check all
bundled packs.

## D6. Reduce motion belongs to the app
No pack can switch on motion for someone whose phone asks for less. Each part obeys that by itself. The same goes for the
cap on text size, the screen reader's words and touch sizes.

## D7. Same look, proven
Before the move, pictures are taken of the main screens (chats, chat, contacts, profile, appearance, new card, a dialog) in all four
themes, light and dark, with the clock standing still. After each step they are taken again and must be equal pixel
by pixel. They are made and compared on the same machine and are not committed: they differ between machines.

Pack files are small and read before the first frame, as the kept choice already is. The background wake on Android reads only the
chosen pack's sounds.

## D8. What comes later, and what the owner must decide then
| Step | Needs |
|---|---|
| Turn a pack off from afar | a list from the user's own server, or a new app version each time |
| Sell a pack | Apple's and Google's own payments, restore on a new phone; prices; whether today's free themes stay free |
| Download a pack | where packs are kept: the app opens connections only to the user's own server, so either that server carries packs or the owner approves an exception |

Two facts for those steps:
- This repo is public. A paid pack must be kept outside it, or anyone can copy it.
- A notification's sound plays without the app. On Android it must ship in the app, so a downloaded pack picks
  one of the sounds already there.

The four themes weigh about 1.2 MB in fonts and sounds. Downloading is worth it for bringing out themes without an app release, not
for a smaller app.

## D9. Fonts and sounds stay in the app for now
In this change a pack names one of the fonts and sound sets the app already ships, and brings no files. Fonts read while the
app runs would be measured differently from built-in ones, so "looks the same" (D7) could not be proven, and until packs
are downloaded such a file ships in the app either way. Files inside a pack come with the download step.

## D10. Folder and class names
`app/lib/app/arcade/` and `ArcadeTokens` keep their names for now. Renaming them would touch nearly every screen while
other work is open, and changes nothing a user or a pack sees.
