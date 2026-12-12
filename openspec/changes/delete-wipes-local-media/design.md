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

## D3. DM reveal vs wipe

The existing DM Reveal (message-deletion: Receiver may reveal in a DM) deliberately
lets a receiver see a deleted original. For media this means: do not erase the DM
cache copy outright — gate it behind Reveal so it is not shown by default. In the
lobby and named groups there is no reveal, so erase outright. A future "delete for
everyone" (open decision) would erase even in a DM.
