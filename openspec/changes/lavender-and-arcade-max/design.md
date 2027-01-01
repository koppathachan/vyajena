# Design: lavender-and-arcade-max

## D1. Two looks, picked from pictures (owner, 2027-01-01)
For the arcade the owner saw three directions: "High score" (black, blue lines, yellow), "Vector" (one
glowing green) and "Marquee" (a lit yellow sign with stripes), and chose High score. The name in the app
is `Arcade Max`.

Today's look was first to live on unchanged as "A Lavender dream". The owner then asked for a real
lavender: no arcade style in the headers, all lines drawn by hand. Of all lavender, lavender with rose and
lavender with leaf green, the owner chose all lavender.

## D2. Who sees what after the update (owner, 2027-01-01)
A Lavender dream is the default, for new people and for everyone on Arcade today.

The phone keeps a theme's enum name under `app-theme`. The enum values are now `lavender`, `arcadeMax`,
`calm` and `bouncy`. The old word `arcade`, no word at all and a word this version does not know all
read as `lavender`. So nothing is converted, and the headless Android wake, which reads the same store
before the app ever starts, agrees with the app. Going back to an older version is safe as well: that one
reads `arcadeMax` and `lavender` as its own default.

```mermaid
flowchart LR
  A["saved: arcade"] --> L[A Lavender dream]
  N[nothing saved] --> L
  U[unknown word] --> L
  C["saved: calm"] --> C2[If you have ADHD]
  B["saved: bouncy"] --> B2[Bouncy Balls]
  M["saved: arcadeMax"] --> M2[Arcade Max]
```

`arcade` must never name a theme again, or people who never picked that theme would land in it.

## D3. The colours

| Role | Lavender light | Lavender dark | Max light | Max dark |
|---|---|---|---|---|
| page | `#EFE8FB` | `#1E1733` | `#EEF1F8` | `#050507` |
| card, bars | `#FBF8FF` | `#2B2247` | `#FFFFFF` | `#0C0D16` |
| text | `#2C2147` | `#F1EBFF` | `#0B0B14` | `#F4F4F4` |
| muted | `#574A78` | `#BDB0DD` | `#4A4F66` | `#A9AFC6` |
| line | `#6A55A6` | `#A995E0` | `#1C3FE0` | `#3F74FF` |
| title | `#6344AE` | `#C9B5FA` | `#C40018` | `#FFE100` |
| accent | `#6344AE` | `#C9B5FA` | `#C40018` | `#FFE100` |
| own message | `#D5C6F5` | `#4D3C85` | `#1C3FE0` | `#1C3FE0` |

Every text has a contrast of at least 4.5:1, tested. The colours of Max's avatars and sender names are
five per palette, tested the same way.

## D4. What each theme is made of

| Part of the old Arcade | Lavender | Arcade Max |
|---|---|---|
| Hand-drawn lines, boxes askew | kept | ruled, 2px, straight |
| Hard box shadow | kept, in pale lavender | none |
| Pixel font | none: titles in Caveat, text in the phone's font | titles and labels |
| Monospace text | none | kept |
| Icons that bob, rows that slide in | kept | kept |
| Sounds | kept | kept |
| Old colours | none | none |

`lively` meant both askew and bobbing. Max bobs and is straight, so it is now two tokens, `askew` and
`bobs`.

## D5. All lines drawn by hand
Some lines were ruled even in the old theme: chips, tick boxes, reaction outlines, the tray's add button,
the picker's cards, the pet's ring, the desktop dividers and the lines of the Pipopipette board. They now
go through the same sketch code. A Pipopipette line has its seed from its place on the board, so a line
and the blinking copy of the last move lie on each other. A switch has no outline: its track is filled.

Not redrawn: polaroid cards, photos, stickers and pets, which are pictures of their own, and the Vyrds board, whose
lines are drawn by the `vyrds_ui` package. That package takes colours only.

## D6. The Vyrds board
`VyrdsGameScreen` takes a `VyrdsTheme`. Lavender and Max pass their own; the other themes keep the
package's standard. Max's board is dark in its light palette too, like a cabinet's screen.

## D7. Nothing flashes
The scan lines are painted once and stand still, on the top and bottom bars only, never over a message.
Motion stays what `Arcade motion` allows, and stops under reduce motion.

## D8. Counters
Max shows an unread count with at least two digits (`02`). A screen reader still hears the plain number.

## D9. Titles in handwriting
Caveat's letters are small for their size, so a title is set at 1.75 times the size of the pixel one (28
instead of 16), and the top bar is 64 points high, so that title and user id still fit at the largest text size.

## D10. A wrong line in the old spec
`Irregular boxes` still said that each bubble sits off the column and is turned. `Compact message runs`
replaced that: bubbles stand in one column, unturned, each with its own outline. The requirement now says so.

## D11. The time in a bubble is no longer faded
The time and the tick were drawn at 60% of the bubble's text colour. On lavender's own-message fill that is
about 3.5:1. They now take the bubble's muted colour, as Calm and Bouncy Balls already did.
