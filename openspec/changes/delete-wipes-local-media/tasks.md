## 1. Client: wipe the local decrypted copy on delete

- [x] 1.1 Core: on applying a `Delete` for a media message, erase the blob's plaintext
  from the media cache (LRU entry keyed by `blob_id`) so it is no longer re-showable;
  mark the message deleted (distinct from expired). Done in `engine::Engine::wipe_cached_media`,
  called from the received-delete path (`messaging::receive_application`, after the
  transaction commits) and the own-delete path (`engine::outbox::apply_own_delete`). The
  `deleted`/`deleted_by_admin` message state (migration 0011, change `delete-messages`) is
  distinct from the `media_expired` table, so a delete is never reported as an expiry.
- [x] 1.2 Lobby / named group: erase outright (no reveal). The wipe runs when the delete is
  authorised by an admin (group context names one); the tombstone replaces the image body,
  so it is not revealable and the image can never be re-fetched.
- [x] 1.3 DM: **owner decision (2026-12-13) — no reveal.** A delete is final in a DM too,
  so the DM Reveal is removed: a DM delete replaces the target's plaintext with the
  `Delete` body and erases any cached media, exactly like a group. Removed
  `Client::reveal`, `messaging::revealed_message`, the bridge `reveal` API and the
  `revealable` field (core + bridge + app).
- [x] 1.4 App: the tombstone ("This message was deleted", with "by the admin") renders
  for a deleted media message (`app/lib/chat/message_tile.dart`); the Reveal affordance
  and its wiring are removed. The ThumbHash-under-tombstone is a spec MAY not reachable
  without a DB-schema change, which this change excludes — left out.

## 2. Server: a purged blob never comes back from a backup

- [x] 2.1 Decide and implement the backup guarantee (design D1): **exclude** (not
  reconcile). `deploy/server/backup.sh` already excludes image blobs (and the merged
  `server-deployment: Backup to the Mac` spec mandates it), and `DownloadBlob` needs both
  the `blobs` row and the bytes behind it, so a restored pre-delete database — with no blob
  files — can never resurrect a purged `blob_id`. No server code change; the drafted
  reconcile presupposed blobs are in the backup, which they are not (design D1). **Owner
  decision D2 — flagged for confirmation.**
- [x] 2.2 `deploy/server/backup.sh` gains an explicit restore-guarantee comment; the change's
  `blob-store: Delete a blob` delta is corrected from reconcile to the exclude guarantee.

## 3. Tests

- [x] 3.1 `client/tests/client/delete_media.rs` (registered in `client/tests/client.rs`;
  the crate compiles its integration tests as one binary): a group delete erases the
  decrypted copy on every device with no reveal; a DM delete erases it too, final with no
  reveal. The text-delete and bridge/app reveal tests are updated to assert finality.
- [x] 3.2 `server/tests/server/blob_backup.rs` (registered in `server/tests/server.rs`):
  restoring a pre-delete backup (the database row returns, the blob file does not) still
  answers `NOT_FOUND`.
- [ ] 3.3 `cargo test --workspace --locked` green; fmt + clippy clean; `cd app &&
  flutter analyze` and `flutter test` clean; `shellcheck deploy/server/*.sh`.
- [ ] 3.4 `openspec validate delete-wipes-local-media --strict` passes.

## 4. Docs

- [x] 4.1 `docs/architecture-decisions.md`: records the deletion guarantee boundary
  (design D2) under Encryption — server copy purged + honest-client local wipe; delivered
  plaintext on a device is unreclaimable; MLS forward secrecy is not retroactive deletion;
  plus the DM-reveal exception and the backup (exclude) guarantee.
