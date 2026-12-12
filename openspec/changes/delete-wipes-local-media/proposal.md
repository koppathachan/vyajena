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
- **DM reveal still works, by gating not by keeping it shown** (`message-deletion:
  Receiver may reveal in a DM`, modified). In a DM the receiver may still reveal the
  original they kept; the change is that the cached image is hidden behind the existing
  Reveal gate rather than shown by default. In the lobby and named groups there is no
  reveal, so the cached plaintext is erased outright.
- **A purged blob is not resurrected by a backup** (`blob-store: Delete a blob`,
  modified). The server's purge SHALL also ensure a restore of a server backup does not
  bring the blob back — backups taken before the delete SHALL NOT be a path by which a
  purged blob returns to service.

## Open decisions (owner)

- **Hard delete in a DM?** Drafted: keep the DM Reveal (hide-not-erase) as today, and
  erase only when the receiver dismisses/declines. Alternative: a sender "delete for
  everyone, no reveal" that erases even in a DM. One bit, owner's call.
- **Backup mechanics.** Whether to exclude the blob directory from
  `deploy/server/backup.sh` entirely, or to reconcile a restore against the live
  `blobs` table and drop orphans. Drafted: reconcile on restore.

## Proto

- None. `Blobs.DeleteBlob` and the `Delete` message body are unchanged; this is client
  cache behaviour plus a server backup-handling guarantee.

## Impact

- Affected specs: `message-deletion` (Deleting media and replies; Receiver may reveal
  in a DM; Deleted media leaves no readable local copy → new), `client-runtime`
  (Deleted media is wiped from the cache → new), `blob-store` (Delete a blob).
- Affected code: `client/src/messaging/` and the media cache in `client/src/store/`
  (erase on delete; gate on reveal in a DM); app media rendering (tombstone over
  ThumbHash); `deploy/server/backup.sh` and the restore path for the backup guarantee.
- No DB-schema change, no proto change. A server deploy only for the backup guarantee;
  an app release for the cache wipe.
- Independent of the two membership changes.
