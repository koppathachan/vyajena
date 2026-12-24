# Design: dm-game-start-waits

## Context

A `GameStart` is an MLS message. A user added to the game group after it was sent has no
key for it, and nothing sends it again. In a DM it names exactly one other player, so a
start they cannot read is a game nobody can play.

## Decisions

**D1. The start waits for both users of the DM.** They come from the DM's own record of
its two users, not from its current members. A user with games off is not waited for, as
before.

**D2. The wait for the other user is never waived (owner, 2026-12-24).** `START_WAIT`
exists so that one phone that cannot be added does not hold up a group. In a DM that
phone is the only opponent. The alternative, sending after 30 s anyway, was rejected: it
shows the starter a game the other user can never see.

**D3. It fails after `GAME_SETUP_TIMEOUT`, not after 30 s.** The failure is the one a
missing referee already gives: same text, same retry, 2 minutes of connected time from
the start or the last connect. A second, shorter limit for this case alone would give up
on a phone that is only slow, and need its own timer.

## Risks

- A user whose phone cannot be added makes every game in that DM end in "Couldn't set up
  the game". That is true, and ordinary messages to them wait in the same way.
- `channel-games` modifies the same requirement. This change starts from its text, so
  archive `channel-games` first.
