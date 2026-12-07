## 0. Before starting

- [x] 0.1 `photo-sticker` merged (the cutout, the core WebP-with-alpha encode and the
      `SegmentationSource` seam this change reuses) — merged
- [x] 0.2 `media-blobs` / image-attach merged (the image blob path a saved sticker
      sends through unchanged) — merged
- [x] 0.3 Owner resolved OD1–OD4 (owner, 2026-12-07): device-local (no sync), single
      stickers (no packs), any image may be saved, a `protocol/` count + total-bytes
      cap (~200, numbers at impl) — see `proposal.md`
- [x] 0.4 No proto, server or core-crypto change is expected; if a byte path forces a
      wire touch, stop and revisit `design.md` D2/D6 before adding one — confirmed: no
      proto/server/crypto change was needed; a saved/sent sticker stays an ordinary Image

## 1. Proto and shared rules

- [x] 1.1 No `.proto` change: a saved/sent sticker is an existing `Image` body;
      reuse `MAX_IMAGE_EDGE`, `MAX_IMAGE_BYTES`, `WEBP_QUALITY`,
      `MAX_THUMBHASH_BYTES`, `BLOB_*` and the `protocol::photo_sticker` RGBA contract
      as-is. `buf lint`, `buf breaking`: nothing to change
- [x] 1.2 `protocol`: add the library-cap constants (OD4 — a max sticker count and a
      max total-bytes) once, used by the core; no wire constants; tests
      `// spec: sticker-library/saved-sticker-library`
      (`protocol/src/sticker_library.rs`: `MAX_SAVED_STICKERS`=200,
      `MAX_STICKER_LIBRARY_BYTES`=64 MiB, `library_has_room`; 2 tests green)

## 2. Spike (at implementation time — not planning)

- [x] 2.1 S1: the core sends stored sticker bytes through the blob/send order with no
      encode step and the receiver renders them identically to a fresh sticker, and
      `content_hash` dedup catches a re-save; record the result and the hash choice in
      `design.md` S1 (done; SHA-256 of the encoded WebP, re-save returns the same id;
      see `design.md` S1 Result)

## 3. Core — the device-local store

- [x] 3.1 A `StickerLibrary` store in the core: a device-local SQLite table of saved
      stickers (encoded WebP bytes, `width`, `height`, ThumbHash, `content_hash`,
      `added_at`), outside MLS group state and never uploaded; `save`, `list`
      (id + thumbnail metadata), `delete`, `reorder`, with `content_hash` dedup and
      the OD4 cap; tests `// spec: client-runtime/saved-sticker-store`,
      `// spec: sticker-library/saved-sticker-library`
      (`client/src/store/sticker_library.rs` + migration `0018`; `Client::save_*`/
      `list_saved_stickers`/`delete_saved_sticker`/`reorder_saved_stickers`)
- [x] 3.2 `send_saved_sticker(sticker_id, conversation)`: the stored WebP goes
      straight into the unchanged image blob crypto, upload-then-send order, cache,
      ack-delete, expiry and resend — **no re-cutout, no re-encode**; sent as an
      `Image` body; tests `// spec: client-runtime/saved-sticker-store`,
      `// spec: sticker-library/a-saved-sticker-is-still-an-ordinary-image`
      (`Client::send_saved_sticker_in` reuses the private `queue_encoded`)
- [x] 3.3 Save-from-received and save-from-cutout both **copy** bytes into the store
      so a saved sticker is independent of the source message's expiry/delete; tests
      `// spec: sticker-library/save-a-sticker`,
      `// spec: sticker-library/the-library-stays-on-the-device`
      (`client/tests/client/sticker_library.rs`, 3 tests green)

## 4. Bridge and native

- [x] 4.1 Bridge `src/api/` entries for `StickerLibrary` (list/save/send/delete/
      reorder) over `client::Client`; `flutter_rust_bridge_codegen generate`; bridge
      end-to-end test (`bridge/tests/sticker_library.rs`)
      (`Core::save_sticker_cutout`/`save_sticker_imported`/`save_sticker_from_message`/
      `saved_stickers`/`saved_sticker_image`/`delete_saved_sticker`/
      `reorder_saved_stickers`/`send_saved_sticker_in`; `SavedStickerView` DTO;
      regen clean; 1 bridge test green)
- [x] 4.2 Import native glue: reuse the existing image picker for import (no new native
      code), no new segmentation code (reuse `photo-sticker`'s). **Export is out of
      scope for this change** — the OS share sheet needs a `share_plus` dependency (a new
      supply-chain surface), and the owner chose to ship import-only (owner, 2026-12-07);
      export is deferred to a future change (see `design.md` D4, `proposal.md`)

## 5. App — the seam and the fake

- [x] 5.1 `sticker_library.dart`: the `StickerLibrary` abstraction and
      `StickerLibraryScope` (mirroring `SegmenterScope`/`VideoScope`); the one place
      that talks to the bridge store; tests `// spec: sticker-library/saved-sticker-library`
      — abstraction (`SavedSticker`, `StickerLibrary`, `StickerLibraryScope`), the
      save-error shape, and the core-backed `CoreStickerLibrary` (maps `SavedStickerView`
      → `SavedSticker`, full/badImage errors) DONE; `CoreService` gained the 8 sticker
      methods (real + fake impls), `StickerLibraryScope` wired at the app root
      (`app.dart`); analyze-clean
- [x] 5.2 `FakeStickerLibrary` in `app/test/support/` (in-memory list, records calls)
      so no widget test touches the core or the OS; tests
      `// spec: sticker-library/saved-sticker-library`
      (`app/test/chat/sticker_library_test.dart`, 5 tests green; `flutter analyze` clean)

## 6. App — save, reuse, manage, import

- [x] 6.1 Save: "Add to my stickers" on the `photo-sticker` cutout preview, and
      "Save to my stickers" on a received image bubble (long-press), both through
      `StickerLibraryScope.of(context)`; widget tests `// spec: app-ui/save-a-sticker`
      (composer `_stickerBar` save button + `message_tile` long-press entry wired from
      `chat_screen._saveReceivedSticker`; full/bad reported, nothing saved)
- [x] 6.2 Reuse: a **Stickers** entry in the composer attachment sheet opening a tray
      of saved stickers (most-recent first); tapping one sends it via
      `send_saved_sticker` into the current conversation, offered wherever images are
      (lobby, named groups, DMs); widget tests `// spec: app-ui/send-a-saved-sticker`
      (`showStickerTray` + composer `_sendSavedSticker`, `chatId` from `_model.chatId`;
      empty state `sticker-tray-empty`)
- [x] 6.3 Manage: a **Your stickers** screen — list, delete, reorder; empty state;
      full-library message when the OD4 cap is hit; widget tests
      `// spec: app-ui/manage-your-stickers`
      (`StickerManageScreen`: `ReorderableListView` + delete + empty state + `sticker-full`
      banner; reached via the tray's Manage button)
- [x] 6.4 Import: import an image from the OS picker into the library (as-is or
      through the cutout, OD3); widget tests `// spec: app-ui/import-a-sticker`
      (manage screen `import-sticker` → cutout/as-is choice → picker →
      `saveCutout`/`saveImported`, full/bad/no-subject reported). **Export is out of
      scope for this change** — deferred to a future change (owner shipped import-only,
      2026-12-07; `share_plus` dependency not added); the app-ui spec delta was trimmed
      to "Import a sticker" with the reason in `design.md` D4

## 7. Docs and check

- [x] 7.1 `docs/architecture-decisions.md`: extend the "Photo stickers" section with
      the device-local library (core store, send-without-re-encode, import via the OS,
      export deferred, no sync in MVP), and record the OD1–OD4 outcomes in "Open
      decisions" (added "A device-local sticker library" subsection + an OD1–OD4 entry)
- [x] 7.2 `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D
      warnings`, `cargo fmt --check`, `buf lint`, `cd app && flutter analyze`,
      `flutter test`, and `openspec validate sticker-library --strict`
      — all green (workspace tests 396+ pass; clippy clean after `black_box`-ing the
      const-cap asserts + dropping an unused test import; flutter 417 pass; strict valid)
