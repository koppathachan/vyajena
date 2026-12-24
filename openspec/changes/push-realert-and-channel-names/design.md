## Context

`push-alert-once` keeps `push_alerted(device_id, server_seq)`: the newest entry an
accepted wake announced. Every backlog ping goes through `messaging::ping_offline`.

```mermaid
flowchart TD
  M[message stored / stream closed] --> C{may alert?}
  C -->|no| L[log reason once]
  C -->|yes| I{10 s since last message ping?}
  I -->|yes| P[wake ping] -->|Sent| K[(push_alerted)]
  I -->|no| T[trailing ping at interval end] --> C
  S[sweep] --> N{nudge interval over?}
  N -->|yes| A[spend attempt] --> P
  N -->|no| L
  O[stream opens] -->|clears| K
```

## Decisions

**D1. Opening a stream clears the mark.** The mark means "an alert for this is on the
screen". The app removes shown alerts when it opens, so after a stream the server can
no longer assume that. The clear runs in the connect transaction; the existing re-ping
on stream loss then alerts once and sets the mark again, so there is one repeat per
open and close, and none while the phone stays closed. Reusing the table needs no
migration.

**D2. A push in flight while the stream opens sets no mark.** Otherwise its late
`Sent` would restore the mark the stream just cleared. `record_alerted` compares the
device's stream-open count, read before the send, inside the database job. Jobs run one
at a time and a stream is registered before its connect job, so either the count
differs or the clear runs later.

**D3. Trailing pings live in the limiter, in memory.** A held-back message records when
its interval ends; a one-second task sends what is due through `ping_offline`, which
checks everything again. An allowed ping settles a trailing one owed for nothing newer.
A restart loses pending ones, but they set no mark, so the sweep retries them. The task
reads the injected clock, so tests move time instead of waiting. All platforms get the
trailing ping: an Android data wake is delayed by the same gap.

**D4. An attempt is spent when a ping is sent.** The bump moves from the sweep to
`ping_offline`, after the limiter allows the ping and before it is sent.

**D5. Skips are logged once per change.** The last logged (reason, newest entry) per
device is kept in memory; the same skip again is silent.

**D6. A name is checked against live channels only.** Channels are stored, merged,
posted to and listed by `channel_id`, so two with one name cannot mix. A joined user
sees both, the archived one marked as archived. `MAX_CHANNELS` still counts archived
channels.

## Known limits

- A phone whose app opens but never completes a `Connect` stream (no `Hello`) leaves
  the mark, so the alert it cleared is not repeated.
- The `channels` change is not archived yet; archive it before this one.
