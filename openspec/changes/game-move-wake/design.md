## Context

The wake push is content-free: one fixed "New message" (invariant). A non-`silent`
`APPLICATION` envelope wakes every offline device it is queued for, except muted
conversations and unsubscribed channels. Game moves are `silent`; only the
game-ending move is not.

## D1 — Target by user, in clear metadata (owner decision 2026-12-18)

The owner chose "wake the next player" over "DM games only". Only the sender's
device knows whose turn it is (from its own fold), so the sender names that user
in a clear `Envelope.wake_user`, as a channel post names its channel. The server
learns whose turn it is per move; nothing else. Rejected: making turn-passing
moves non-`silent` with no target. In a DM that wakes only the opponent, but in a
group or the lobby every member would get "New message" on every move.

## D2 — Which moves wake

The move's own snapshot says whose turn is next. A move wakes that user when they
are not the sender: a capture keeps the turn and stays `silent`. The game-ending
move keeps today's behaviour (not `silent`, no target): every player is woken for
the result (local-notifications: Game over raises a first-person notification).
Join, Begin, Resign and Timeout stay `silent`.

## D3 — Server rules

- `wake_user` only on a non-`silent` `APPLICATION` envelope; anywhere else it is
  `REJECTION_REASON_MALFORMED`.
- Stored as the username when its `server_id` is this server, else as an empty
  string, which matches no local device. The push gate adds
  `e.wake_user IS NULL OR e.wake_user = dv.username`. Delivery is unchanged: every
  member still receives the envelope.
- Federation: the forwarded envelope carries `wake_user`; the receiving server
  applies the same rule against its own `server_id`.

## D4 — Rollout

An older server ignores field 14. A new client on an old server would wake every
group member with "New message" on each turn-passing move. Deploy the server
before releasing the app.

## What the woken device shows

After catch-up, a game waiting on the user already counts as unread in its
conversation (`Store::games_waiting_in`), so the existing local notification for
that conversation fires. No new notification text in this change.
