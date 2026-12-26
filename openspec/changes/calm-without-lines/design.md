# Design: calm-without-lines

## D1. Calm is replaced, not joined
Two quiet, silent themes would differ only in their lines. The enum value `calm` stays, and it is
what a phone keeps, so nothing has to be migrated.

## D2. The colours

| Role | Light | Dark | Used for |
|---|---|---|---|
| page | `#F4F1EA` | `#1A1916` | page, top bar, tab bar, composer bar |
| row | `#E9E3D6` | `#2A2822` | an unread chat's row, cards |
| field | `#E2DBCB` | `#36332C` | text fields, quotes, reactions, menus, sheets, dialogs, quiet buttons |
| fieldFocus | `#CDC1A6` | `#4C463A` | the text field being written in |
| mine | `#D9CFBA` | `#48433A` | one's own messages |
| mention | `#F0CFA0` | `#5E401C` | a message that mentions the reader |
| avatar | `#D3C9B4` | `#48433A` | every avatar |
| text | `#2A2722` | `#EAE6DC` | text, icons; the fill of a focused button |
| muted | `#554F45` | `#C2BBAC` | times, previews, hints |
| accent | `#8A4510` | `#E5B07A` | send, main buttons, chosen tab, unread number, own reaction, links |
| onAccent | `#FFFFFF` | `#2B1704` | text on the accent |
| error | `#8C1D18` | `#FFB4AB` | failed sends, field errors |
| onError | `#FFFFFF` | `#3A0806` | text on the error fill |
| disabled | `#625C51` | `#A59E8F` | disabled labels |
| off | `#7A7365` | `#8F8878` | the track of a switch that is off |
| online | `#2C6A3B` | `#7CC98F` | the online mark |

Lowest text contrast: 4.55:1 in light (muted on fieldFocus) and 4.73:1 in dark (disabled on field).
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
| Chosen tab, segment or theme | accent | filled icon or tick |
| Own reaction | accent | screen-reader label |
| Failed send | error | `!` and words |
| Field with an error | field | error icon and words under it |
| Focused button (keyboard, switch access) | text, its icon in page | about 13:1 against the page |
| Field being written in | fieldFocus | cursor in the accent, label in bold |
| Switch | accent or off | place of the thumb, a tick when on |
| Online, Offline | online, error | a round dot, a short flat dash |

The accent is at least 5.8:1 against the page under simulated colour blindness.

## D4. One token for "no lines"
`ArcadeTokens` gets `flat`, true for Calm. What Bouncy Balls already does without lines moves from
`bouncy` to a getter `lineless` (`bouncy || flat`): transparent rules, no drawn dividers, plain
shapes. What is Bouncy Balls' own (balls, see-through fills, capitals, floating bar) stays on
`bouncy`. Boxes that pass a line colour by hand (reactions, the pet's ring, presence marks, the pet
picker, sticker text, the composer's preview, the desktop panes) read `lineless` too.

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
- "Fix four media and sticker problems" edits the media and sticker files. Tasks 3.3 and 3.4 start
  from `main` after it has merged.
