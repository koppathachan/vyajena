# Design: lavender-and-arcade-max

## D1. Two looks, picked from pictures (owner, 2027-01-01)
For the arcade the owner saw three directions: "High score" (black, blue lines, yellow), "Vector" (one
glowing green) and "Marquee" (a lit yellow sign with stripes), and chose High score. The name in the app
is `Arcade Max`. After seeing it in the app the owner asked for fighting-game colours and fire, and chose the
palette "Street brawl" (D3).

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

| Role | Lavender light | Lavender dark | Arcade Max |
|---|---|---|---|
| page | `#FBF4E4` | `#1E1733` | `#0A0E33` |
| card, bars | `#FFFCF4` | `#2B2247` | `#121850` |
| text | `#2C2147` | `#F1EBFF` | `#FFF6E0` |
| muted | `#574A78` | `#BDB0DD` | `#D6DAF6` |
| line | `#6A55A6` | `#A995E0` | `#FF8A1F` |
| title | `#6344AE` | `#C9B5FA` | `#FFD23F` |
| accent | `#6344AE` | `#C9B5FA` | `#FFB81A` |
| own message | `#D5C6F5` | `#4D3C85` | `#1D4ED8` |

The light page was pale lavender first. The owner asked for cream with lavender on it, and for no red in
Arcade Max (2027-01-01).

Every text has a contrast of at least 4.5:1, tested. The colours of Max's avatars and sender names are
five per palette, tested the same way.

## D4. What each theme is made of

| Part of the old Arcade | Lavender | Arcade Max |
|---|---|---|
| Hand-drawn lines, boxes askew | kept | ruled, 2px, straight |
| Hard box shadow | kept, in pale lavender | none |
| Pixel font | none: titles in Caveat, text in the phone's font | titles and labels |
| Monospace text | none | kept |
| Icons that bob | kept | round in a circle |
| Rows that slide in | kept | kept, and a message that comes |
| Sounds | kept | kept |
| Old colours | none | none |

`lively` meant both askew and bobbing. Max bobs and is straight, so it is now two tokens, `askew` and
`bobs`.

## D5. All lines drawn by hand
Some lines were ruled even in the old theme: chips, tick boxes, reaction outlines, the tray's add button,
the picker's cards, the pet's ring, the desktop dividers and the lines of the Pipopipette board. They now
go through the same sketch code. A Pipopipette line has its seed from its place on the board, so a line
and the blinking copy of the last move lie on each other. A switch has no outline: its track is filled.

Not redrawn: polaroid cards, photos, stickers and pets, which are pictures of their own, and the Vyrds board (D6).

A stroke is a filled shape, not a line of one width: the pen presses up to 55% harder or softer along the
way, in two slow waves. The rules (the edge of a top or bottom bar, a divider) also tilt by 1.5 to 3px
from end to end, and the bar's fill follows. Width, tilt and wobble all come from the seed, so a repaint
never changes them (owner, 2027-01-01).

## D6. The Vyrds board is left alone
A first version coloured the board to match. The owner parked that (2027-01-01): the board is its own
package and looks the same in every theme today, so it stays that way in all of them.

## D7. Nothing flashes
The scan lines are painted once and stand still, on the top and bottom bars only, never over a message.
The fire changes square by square; over a patch of 42px its brightness moves by less than a tenth of full
white from one step to the next, which is what WCAG counts as a flash (tested). The chain moves by less than one square a
step. All motion stops under reduce motion.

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

## D12. Arcade Max is always dark (owner, 2027-01-01)
Its light palette needed a red accent, which the owner does not want, and the look is a lit screen in a dim
room. So Max has one palette. While it is chosen, Appearance says so in place of the Auto, Light and Dark
list; the kept choice is not touched and counts again in the next theme.

## D13. Fire (owner, 2027-01-01)
Chosen from five moving backgrounds, at 70%. At that strength only text in a box is readable, so it is that strong
in a chat only, where texts that lie on the page get a plate, and 15% elsewhere. WCAG 2.2.2 asks for a way to stop
what moves longer than 5 seconds, hence the switch `Moving fire and chain`, kept under `moving-background`.

Fire, chain and Bouncy Balls' drift share one base, `MovingBackground`: a timer that runs only while a visible page
listens and the app is in front.

## D14. Chain (owner, 2027-01-01)
It replaces the double line: a glowing chain that sags and rocks in the wind, with a light running along it. It first
hung in three sags that moved one after the other; the owner chose one slight sag with one motion. A
theme's `ShapeBorder` cannot move, so each page's bar comes from `pageBar`, which puts the chain behind the title. The
chain hangs a few pixels over the page, above its content, and takes no touches. The bar is 88 points high, so that
the largest title stays clear of it.

## D15. Power ball and slide in (owner, 2027-01-01)
An own message comes by power ball, a received one slides in, both under Arcade Max only. The owner saw sliding
boxes and pen lines that redraw themselves for Lavender as well, and wants its boxes still.

## D16. No shared box for texts in a row (owner, 2027-01-02)
1.22.0 put the texts of a run into one box under A Lavender dream. A swipe to reply then pulled a text out of the
box, which looked odd. So each message has its own bubble again, in every theme.

## D17. The line of an own message
It was blue on blue and hardly visible in Arcade Max. All boxes now have the same orange line.

## D18. Cartridge card (owner, 2027-01-02)
The paper polaroid did not fit Arcade Max, and the plates behind the name and the time beside it looked like blue strips. The
owner chose a game cartridge from three drafts (a cabinet screen, a cartridge, the paper without strips). It stands
upright, because its squares would blur when turned. The name and the time get a dark line round their letters.

## D19. A faster power ball (owner, 2027-01-02)
600ms in place of 900ms, a number in the theme's pack.

## D20. Every living pet walks, with a health bar (owner, 2027-01-02)
A pet that was hungry, overfed or asleep stood still, which looked broken. Now only a dead one does. Other members' pets have a health bar in
place of the tint. It has five blocks for the five coarse states others already get: nothing new leaves the phone, and who does not
share the state has no bar.

## D21. Hanging game sign (owner, 2027-01-02)
The plain chip under the chain looked odd. The owner chose a sign that hangs from the chain, from three drafts (a scoreboard strip, the sign, the
strip without a chain). It takes its own room above the messages, so it never covers one.
