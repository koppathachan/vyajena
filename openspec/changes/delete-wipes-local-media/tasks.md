## 1. Client: wipe the local decrypted copy on delete

- [ ] 1.1 Core: on applying a `Delete` for a media message, erase the blob's plaintext
  from the media cache (LRU entry keyed by `blob_id`) so it is no longer re-showable;
  mark the message deleted (distinct from expired).
- [ ] 1.2 Lobby / named group: erase outright (no reveal).
- [ ] 1.3 DM: move the kept original behind the existing Reveal gate
  (message-deletion: Receiver may reveal in a DM) rather than showing it by default.
- [ ] 1.4 App: show the tombstone over the message's ThumbHash placeholder, clearly
  "sender deleted this" (and "by the admin" where that applies).

## 2. Server: a purged blob never comes back from a backup

- [ ] 2.1 Decide and implement the backup guarantee (design D1): reconcile a restore
  against the live `blobs` table and drop orphaned files, or exclude the blob dir from
  `deploy/server/backup.sh`. No purged `blob_id` returns to `Blobs.DownloadBlob`.
- [ ] 2.2 `deploy/server/backup.sh` / restore docs updated accordingly.

## 3. Tests

- [ ] 3.1 `client/tests/delete_media.rs`: after a delete, the receiver's cache holds no
  plaintext for the `blob_id` and the image cannot be re-shown; in a DM the original is
  revealable but hidden by default; in a named group there is no reveal.
- [ ] 3.2 `server/tests/blob_backup.rs`: a blob deleted after a backup is not
  resurrected by restoring that backup — `DownloadBlob` still answers `NOT_FOUND`.
- [ ] 3.3 `cargo test --workspace --locked` green; fmt + clippy clean; `cd app &&
  flutter analyze` and `flutter test` clean; `shellcheck deploy/server/*.sh`.
- [ ] 3.4 `openspec validate delete-wipes-local-media --strict` passes.

## 4. Docs

- [ ] 4.1 `docs/architecture-decisions.md`: record the deletion guarantee boundary
  (design D2) — server copy purged + honest-client local wipe; delivered plaintext on a
  device is unreclaimable; MLS forward secrecy is not retroactive deletion.
