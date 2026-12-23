# Design: daily-use-fixes

## D1 The pet drains by half-life, not by a fixed amount

**Cause.** A feed adds 0.30 at most every 6 hours, so a waking day of 14 hours gives 3
feeds (+0.90), and the drain took 1.00 a day. Every pattern of use shorter than about 18
hours a day therefore ended at zero. Replayed over two weeks, 8:00 to 22:00 chatting is
hungry 39% of the time, 9:00 to 18:00 64%, once a day 84%.

No fixed drain fixes this: whatever is fed above it climbs to the cap, whatever is below
it falls to zero. With a 48-hour drain the all-day user is overfed 80% of the time and
the once-a-day user still hungry 70%. A half-life settles at a level instead.

| Number | Before | Now |
|---|---|---|
| Feed step | 0.30 | 0.16 |
| Feed cooldown | 6 h | 6 h |
| Drain | 1.00 a day | half every 24 h |
| Hungry below | 0.15 | 0.10 |

Result: all-day use stays between about 0.5 and 0.82, one sitting a day between 0.16 and
0.32, both healthy at every hour. Silence turns hungry after about 1.5 to 3 days,
depending on how full the pet was. Feeding every 6 hours around the clock still reads
overfed after each feed, and never stays at the cap, so overfeeding still never kills.

A feed that arrives late adds what is left of it: `step * 2^-(age / 24 h)`. Order does
not matter for this drain, so a device that was off all day reaches the same level as
the one that sent (up to the clamp at 1). The time is the server's `accepted_at`.

Migration 0038 raises a bucket below 0.5 to 0.5, since the old drain emptied it.

**Second cause.** The danger clock counted from when the stream opened, so a device that
stayed connected for two days read hungry, and weak after four. A connected device now
counts as active.

Ruled out: profile sync (#216, #217) carries only the pet's identity and coarse band,
never the bucket, so no device overwrites another's level.

## D2 A dead connection is found in seconds

**Baseline** on a temp server behind a test relay with added delay, from starting the
core to its waiting message being accepted:

| Round trip | Saved session | New session |
|---|---|---|
| 33 ms | 0.21 s | 0.30 s |
| 100 ms | 0.53 s | 0.86 s |
| 260 ms | 1.37 s | 2.13 s |

With the connection frozen (open, carrying nothing) and the app reporting the network
change, the message took **50 s**: `reconnect_now` did nothing while "connected", and the
core only gave up after the 90-second idle timeout or when the server closed first.

```mermaid
flowchart LR
  N[Network change] --> C{Connected?}
  C -- no --> R[Connect now]
  C -- yes --> H[Heartbeat]
  H -- frame within 5 s --> K[Keep]
  H -- nothing --> D[Drop] --> R
```

The keepalive covers a change nobody reports, and calls the engine waits on inline, which
had no timeout of their own. Its 20-second reply timeout equals the server's, which
already allows for a slow uplink.

**Logs from a phone (2026-12-23, app 1.15.1).** Over 2 hours 11 minutes before a planned
relay move, the core dropped its connection three times as "the server went quiet", so
each time it heard nothing for 90 seconds. The app was open on strong Wi-Fi each time, no
network change ended the wait, and the new connection was up within 0.7 seconds. After
the first one three unread messages arrived at once. The keepalive alone cuts such a wait
to 30 seconds. That is still long for someone who just pressed send, so an unanswered
envelope starts the same check: 3 seconds, then a heartbeat with 5 seconds to be
answered, 8 in all. The check is a heartbeat and not the envelope itself because the
server may rightly not answer an envelope (one forwarded to another server). It also
finds a stream that is stuck while HTTP/2 still answers PINGs.

What killed those connections is not known. A longer stall the same day began in the
minute of the relay move and is explained by it. Failed connection attempts are now
logged at info level, since that log could not show them.

## D3 Fewer round trips before the first send

`GetSelf` ran before the outbox on each connect. It now runs after it, saving one round
trip. The client's socket had Nagle's algorithm on, which can hold a small write for a
round trip; loopback tests cannot show that cost.

## D4 The pet dies after five days away

Owner decision (2026-12-23). Weak moves from 4 to 3 days, critical from 6 to 4, and death
from the server's 7-day removal to 5 days. Hungry (2 days), the server's timeout and the
message cutoff stay.

The server's notice comes only after 7 days, so the client now measures the absence
itself, from the last connect it stored. It must not decide at once: a phone left off for
6 days knows nothing of the laptop its user chatted from, and a death spreads to every
device. The server answers a heartbeat only after the stored messages, so a device back
from a long absence sends one and decides on the answer. By then each message from an own
device has moved the last activity to when the server accepted it.

Until that answer the stored time is left alone, so closing the app in between loses
nothing. Each later heartbeat answer refreshes it, so a device that stayed connected for
days and then crashed does not look absent.

Limit: only messages show activity on another device. Someone who only reads on one device
for 5 days, and then opens another that was off, loses the pet.
