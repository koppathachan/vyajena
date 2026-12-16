## Why

When a sender deletes an image, the server blob is purged (`blob-store: Delete a
blob`, `std::fs::remove_file`) and a tombstone is shown — but a recipient who already
opened the image keeps the decrypted plaintext in its media cache, and the app can
still show it. So a "deleted" image can still be seen on the recipient's phone, and it
is not clear the sender deleted it.

Two things are conflated: purging the *server* copy (done) and removing the *local
decrypted* copy (not done). The gap is the local cache.

The limit, stated plainly so we do not over-promise: there is no way to truly delete
content a device has already decrypted. End-to-end encryption and MLS forward secrecy
protect *future* epoch keys, not plaintext a recipient already holds; "rewriting
history" does not reclaim it, and a modified client can always keep the bytes. The
achievable guarantee is: the server copy is gone, and every *honest* client wipes its
local decrypted copy and shows a clear "sender deleted this" tombstone.

## What Changes

- **Honest clients wipe the local decrypted copy on delete** (`message-deletion:
  Deleting media and replies`, modified; `client-runtime: Deleted media is wiped from
  the cache`, new). On a honoured media delete, every client that holds the blob's
  plaintext in its media cache SHALL erase it, so the image can no longer be shown as a
  normal image. The ThumbHash placeholder (which lives in the message, not the blob)
  MAY remain under the tombstone to keep layout.
- **A delete is final everywhere — DM Reveal is removed** (`message-deletion: Receiver
  may reveal in a DM`, removed; `Tombstone, not erasure`, modified). Owner decision
  (2026-12-13): the DM Reveal affordance is dropped. A deleted message — text or image —
  shows only the tombstone, in a DM as in the lobby and named groups; the target's
  plaintext is replaced by the `Delete` body and any cached media is erased. DMs now
  behave exactly like groups, which removes the whole DM special-case.
- **A purged blob is not resurrected by a backup** (`blob-store: Delete a blob`,
  modified). The server's purge SHALL also ensure a restore of a server backup does not
  bring the blob back — backups taken before the delete SHALL NOT be a path by which a
  purged blob returns to service.

## Owner decisions (resolved 2026-12-13)

- **Hard delete in a DM? Yes — no reveal.** The DM Reveal is removed: a delete is final
  in every chat, so a deleted message shows only the tombstone and any cached media is
  erased, DMs included. (Drafted default was to keep the DM Reveal; the owner rejected
  it as confusing. This drops the DM special-case entirely — DMs behave like groups.)
- **Backup mechanics: exclude, not reconcile.** Image blobs are never copied into a
  backup (`server-deployment: Backup to the Mac`, already merged), so a restored
  pre-delete database has a stale metadata row but no bytes and `DownloadBlob` answers
  `NOT_FOUND`. The drafted "reconcile on restore" presupposed blobs are in the backup;
  they are not, so it would be a no-op. No server code change (design D1).

## Proto

- None. `Blobs.DeleteBlob` and the `Delete` message body are unchanged; this is client
  cache behaviour plus a server backup-handling guarantee.

## Impact

- Affected specs: `message-deletion` (Tombstone, not erasure → modified; Deleting media
  and replies → modified; Receiver may reveal in a DM → **removed**; Deleted media
  leaves no readable local copy → new), `client-runtime` (Deleted media is wiped from
  the cache → new), `blob-store` (Delete a blob → modified).
- Affected code: `client/src/messaging/`, `client/src/engine/` and the media cache
  (erase on delete in every chat); `client/src/client.rs` (`reveal` removed);
  `bridge/src/api/` (`reveal` and the `revealable` field removed; frb regen); the app
  (tombstone; Reveal affordance removed); `deploy/server/backup.sh` (restore guarantee).
- No DB-schema change, no proto change. A server deploy only for the backup guarantee;
  an app release for the cache wipe.
- Independent of the two membership changes.
