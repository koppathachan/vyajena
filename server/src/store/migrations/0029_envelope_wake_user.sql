-- Change `game-move-wake` (message-delivery: A wake can target one user). The
-- username the sender named in `Envelope.wake_user`, when that user is on this
-- server; '' when the named user is on another server (it matches no local
-- device); NULL when the envelope names none (every recipient may be woken).
ALTER TABLE envelopes ADD COLUMN wake_user TEXT;
