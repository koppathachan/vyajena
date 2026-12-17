# Design — delete-wipes-local-media

## D1. Backup must not resurrect a purged blob

`Blobs.DeleteBlob` removes the live file, but `deploy/server/backup.sh` may hold a copy
taken before the delete. Two options:

- **Reconcile on restore (drafted).** On restoring a backup, drop any blob file whose
  `blob_id` is not in the live `blobs` table. The `blobs` table is in the SQLite backup
  and reflects deletes, so a restored-but-deleted blob has no row and is pruned.
- Exclude the blob directory from backups entirely. Simpler, but loses crash recovery
  of in-flight media.

Either way the invariant is: a `blob_id` that was purged never answers anything but
`NOT_FOUND`, restore included.

**Resolved: exclude (the drafted reconcile was built on a false premise).** The drafted
reconcile assumes blob files are in the backup. They are not, and never were: the
already-merged `server-deployment: Backup to the Mac` requirement says the backup
"SHALL NOT copy image blobs" (encrypted, 7-day, re-sendable), and `deploy/server/backup.sh`
only ever copies `/var/lib/vyajena` (database + keys), which the blob directory sits
outside of. So "reconcile and drop orphaned blob files on restore" has nothing to
reconcile — there are no restored blob files to drop.

The invariant holds structurally under exclude, with no new code: `DownloadBlob`
requires *both* a live `blobs` metadata row *and* the bytes behind it in the blob store
(`backend.get` → `NOT_FOUND` when the file is absent). A purge removes both the file and
the row. Restoring a pre-delete database brings back at most the stale metadata row; the
file was removed at delete time and is not in any backup, so `backend.get` returns
nothing and `DownloadBlob` answers `NOT_FOUND`. The stale row simply ages out at its
original expiry.

Per CLAUDE.md rule 5, the change's `blob-store: Delete a blob` delta (requirement and
the "Restore does not resurrect a purged blob" scenario) is corrected from the reconcile
mechanism to this exclude guarantee, so it is consistent with the `server-deployment`
spec. `deploy/server/backup.sh` gains an explicit restore-guarantee comment. **This is
owner decision D2 — recommended resolution is exclude (status quo); flagged for
confirmation.**

## D2. The deletion guarantee boundary (say it plainly)

```
server blob         -> truly deleted (one copy, fs remove_file; backups reconciled)
honest recipient    -> local decrypted copy wiped on delete; tombstone shown
dishonest recipient -> may keep the bytes; nothing can prevent this
already-decrypted   -> unreclaimable by any protocol; FS/MLS do not retroactively delete
```

MLS forward secrecy protects *future* epoch keys, not plaintext a device already
decrypted. "Rewrite history to truly delete" is not achievable and must not be
promised. What we promise and test: server copy gone, honest clients wipe and tombstone.

## D3. DM reveal vs wipe — resolved: no reveal (2026-12-13)

The drafted design kept the DM Reveal and gated the cached picture behind it. The owner
rejected that: a delete should be final everywhere. So the DM Reveal is **removed** —
`message-deletion: Receiver may reveal in a DM` is deleted, and a DM delete now behaves
exactly like a group delete: the target's plaintext is replaced by the `Delete` body and
any cached media is erased. This is simpler (no DM special-case in the core, bridge or
app) and closes the one path that kept a decrypted picture on an honest device.

Removed with it: `Client::reveal`, `messaging::revealed_message`, the bridge `reveal`
API, and the `revealable` field on the deleted-message body (core, bridge and app). The
`hidden` flag on the applied delete row stays (it still hides the delete row whose target
carries the tombstone).

## Archive status (2026-12-16)

All code, test and doc tasks are done; 3.3 and 3.4 re-run green before archive. Owner-only: decision D2 (task 2.1, restore excludes deleted blobs rather than reconciling) is shipped as flagged for the owner's confirmation.
