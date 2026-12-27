# Design: calm-without-lines

## D1. Calm is replaced, not joined
Two quiet, silent themes would differ only in their lines. The enum value `calm` stays, and it is
what a phone keeps, so nothing has to be migrated.

## D1a. The name and the hue (owner, 2026-12-27)
The owner asked for a green shade in place of brown, and for the name to say who the theme is for:
the app shows it as `If you have ADHD`. The specs and the code keep calling it Calm, and so does
what a phone has stored, so nobody's choice is lost. Each green has the brightness of the brown it
replaces, so the contrasts stay as they were.

## D2. The colours

| Role | Light | Dark | Used for |
|---|---|---|---|
| page | `#EBF4EB` | `#151A17` | page, top bar, tab bar, composer bar, sheets, dialogs |
| row | `#D7E8D9` | `#212A24` | an unread chat's row, cards |
| field | `#CDE1D0` | `#2A362E` | text fields, quotes, reactions, menus, snack bars, quiet buttons |
| fieldFocus | `#A6CBAF` | `#374B3D` | the text field being written in, a row with keyboard focus |
| mine | `#B7D8BC` | `#34483B` | one's own messages |
| mention | `#D1DC6A` | `#45491C` | a message that mentions the reader |
| avatar | `#B4D1BB` | `#34483B` | every avatar |
| text | `#212924` | `#DEE9DF` | text, icons; the fill of a focused button |
| muted | `#445348` | `#AEC0B1` | times, previews, hints |
| accent | `#18643B` | `#7ECA98` | send, main buttons, chosen tab, unread number, own reaction, links |
| onAccent | `#FFFFFF` | `#082012` | text on the accent |
| error | `#8C1D18` | `#FFB4AB` | failed sends, field errors |
| onError | `#FFFFFF` | `#3A0806` | text on the error fill |
| disabled | `#526055` | `#91A394` | disabled labels |
| off | `#65796A` | `#7A8E7D` | the track of a switch that is off |
| online | `#196B40` | `#7AC995` | the online mark |

Lowest text contrast: 4.57:1 in light (muted on fieldFocus) and 4.73:1 in dark (disabled on field).
Messages have at least 9.6:1 in light and 7.5:1 in dark. The accent is text only on page, row, field, mine
and mention; in light it falls below 4.5:1 on avatar and fieldFocus, so text there uses `text`.

## D3. Soft fills are not enough on their own
Neighbouring fills differ by only 1.1 to 1.8:1, also with colour-blind sight simulated. That is the
calm the owner chose, and it is too little to carry meaning. So a fill is never the only sign:

| Thing | Fill | Also shown by |
|---|---|---|
| Own message | mine | right side |
| Message that mentions the reader | mention | the name as a solid accent chip |
| Unread chat | row | bold name, number |
| Chosen tab or segment | accent | the tab's name, a tick |
| Chosen theme | none | a tick |
| Own reaction | accent | screen-reader label |
| Failed send | error | `!` and words |
| Field with an error | field | bold words under it |
| Focused button (keyboard, switch access) | text, its icon in page | about 13:1 against the page |
| Focused button that is filled with the accent | mention, its icon in text | about 4.8:1 against the accent |
| Focused row | fieldFocus | nothing else, see below |
| Field being written in | fieldFocus | cursor in the accent, label in bold |
| Switch | accent or off | place of the thumb, a tick when on |
| Online, Offline | online, error | a round dot, a short flat dash |

Sheets and dialogs lie on a dimmed page, so they take the page's colour and the fields in them keep
a fill of their own. Menus and snack bars lie on an undimmed page and take the field's. A quote inside a filled bubble
(an own message, a mention) takes the page's colour, which is further from the bubble than the field.

The dark fill of a focused button is only 1.6 to 2.1:1 against the accent, so a button that already
has the accent turns to the yellow-green of a mention instead.

A focused row cannot swap its colours: it holds an avatar, a badge and grey text. It takes the
strongest soft fill, 1.6:1 against the page in light and 1.9:1 in dark, across the whole row.

A group and the lobby have one round avatar like a person's, with a people glyph and a `#` in place
of the letter: the second tile behind a group's would run into the first without a line between.

The accent is at least 5.8:1 against the page under simulated colour blindness.

## D4. One token for "no lines"
`ArcadeTokens` gets `calm`, Calm's own fills, null in the other themes. What Bouncy Balls already
does without lines moves from `bouncy` to a getter `lineless`, true for both: transparent rules, no drawn dividers, plain
shapes. What is Bouncy Balls' own (balls, see-through fills, capitals, floating bar) stays on
`bouncy`. Boxes that pass a line colour by hand (reactions, the pet's ring, presence marks, the pet
picker, sticker text, the composer's preview) read `lineless` too. On the desktop the rail has the row
fill, and a 24-point gap parts the list from the open chat.

Corners are 16 points for messages and cards, and round ends for fields, buttons and the chosen tab.

Not redrawn, because they are pictures of their own: polaroid cards, game boards, photos, stickers
and the pets.

## D5. Calm counts as reduced motion
The app already stands still under the phone's reduce-motion setting. Under Calm the app's root sets
the same `MediaQuery.disableAnimations`, so there is one rule instead of a check in each widget, and
later features follow it by themselves. Two places need work: the connection icon reads the setting
past `MediaQuery`, and a DM's row swaps its line on a timer.

```mermaid
flowchart LR
  P[Phone: reduce motion] --> R{still?}
  C[Theme: Calm] --> R
  R -->|yes| S[pets, rows, icon, DM line and stickers stand still]
  T[Tap on a video sticker] --> Q{phone reduces motion?}
  Q -->|no| O[plays once, then still]
  Q -->|yes| K[stays still; its sound can be heard]
```

What answers the user still moves: opening a page or sheet, sliding to cancel, a video that was
started, the progress of an upload, and the text cursor.

## D6. A tapped sticker
Under Calm a video sticker shows its first picture and a play mark. A tap plays it once, with its
sound if it has one, then it is still again. Leaving the screen stops it. This is Calm's exception
to `Play a video sticker` and to the muted loop in `Hear a video sticker`.

## D7. Text
The phone's own font (no font file). Messages, names and text fields 16, previews and buttons 14,
times and small labels 12; line height 1.4. No text is smaller than 12. The app's cap on the text scale stays.

## D8. Other work in flight
- `about-chat-list` would show a DM's `about` in place of the last message. Under Calm the line
  never swaps; if that change is built, Calm shows whatever line it settles on.
- "Fix four media and sticker problems" edited the media and sticker files. Tasks 3.3 and 3.4 start
  from `main` after it has merged.
