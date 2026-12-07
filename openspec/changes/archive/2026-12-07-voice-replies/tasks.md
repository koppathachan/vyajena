# Tasks

Proto-first, then core, bridge, app. Builds serialise on the shared external-disk
cargo target. Tick a task only when its tests pass.

> **Reconciliation (2026-12-07).** On reconciling the spec against the code, the
> proto, core and bridge layers (sections 1–3) and the app production code
> (4.1–4.3) were already implemented and merged on `main`: the same `ReplyTo`
> machinery (`original_kind`/`original_duration_ms`/`original_thumbhash`,
> `Audio.reply_to`, the kind-driven quote preview, and `send_audio(_in)` taking
> `reply_to`) landed incrementally via the `video-messages` change and the
> "reply-to-video quote" fix (PR #54). The core round-trip tests
> (`client/tests/client/audio_content.rs`) were present and spec-tagged. The one
> genuine gap was the two `app-ui` requirements had no spec-tagged widget tests;
> this change adds them (4.4, `app/test/chat/voice_reply_test.dart`). No Rust was
> changed here, so the cargo checks in 5.1 are inherited from `main` (CI-green);
> `cargo fmt --check`, `flutter analyze`, `flutter test` and
> `openspec validate --strict` were re-run and pass.

## 1. Proto (message-content: Voice replies; Reply quote describes the original's kind)

- [x] 1.1 `proto/vyajena/v1/content.proto`: add `ReplyTo.original_kind = 4`
  (`enum OriginalKind { UNSPECIFIED, TEXT, IMAGE, AUDIO }`),
  `ReplyTo.original_duration_ms = 5`, `ReplyTo.original_thumbhash = 6`; add
  `Audio.reply_to = 6`. *(Already on `main`; `OriginalKind` also carries a
  `VIDEO` value from `video-messages`.)*
- [x] 1.2 `cargo run -p pbgen` and commit the regenerated `pb.rs` files. *(On
  `main`.)*
- [x] 1.3 `buf lint` and `buf breaking --against '.git#branch=main'` are clean.
  *(Additive `ReplyTo`/`Audio` fields + new enum; merged on `main`, CI-green.)*

## 2. Core (message-content: Voice replies; Reply quote describes the original's kind)

- [x] 2.1 `reply_ref` (`client/src/client.rs`): set `original_kind` from the
  decoded original body, `original_duration_ms` from an audio original's duration,
  and `original_thumbhash` from a picture original's ThumbHash (0/empty otherwise);
  keep the text quote (and a picture's caption) as today. *(On `main`.)*
- [x] 2.2 Encode/decode (`client/src/messaging/mod.rs`): carry the new `ReplyTo`
  fields; add an `encode_audio`-with-reply path; map `Audio.reply_to` on decode
  into the audio content / event. *(On `main`: `encode_audio`,
  `reply_to_pb`/`reply_from_pb`, `decode_audio`.)*
- [x] 2.3 `send_audio_in` (`client/src/client.rs`): accept `reply_to:
  Option<MessageId>`, build the `ReplyTo` via `reply_ref`, and put it on the `Audio`
  body. Keep text and image replies unchanged. *(On `main`; `send_audio` and
  `resend_audio` carry it too.)*
- [x] 2.4 Event `Reply` (`client/src/events.rs`): carry the original's kind and
  duration so the UI can render the preview without the original. *(On `main`:
  `Reply { kind, duration_ms, thumbhash, .. }`, `ReplyOriginalKind`.)*
- [x] 2.5 Core tests (`client/tests/`): `// spec: message-content/voice-replies`
  and `// spec: message-content/reply-quote-describes-the-original-s-kind` — a voice
  reply round-trips its `reply_to`; a reply to a voice original carries kind=AUDIO
  and the duration with an empty text quote; text replies unchanged. *(On `main`:
  `client/tests/client/audio_content.rs`.)*

## 3. Bridge

- [x] 3.1 `bridge/src/api/core.rs`: `send_audio_in` (and `send_audio`) gain
  `reply_to: Option<i64>`, forwarded to the core. *(On `main`.)*
- [x] 3.2 `bridge/src/api/types.rs` / events: the reply view carries `kind` and
  `duration_ms`. *(On `main`: `ReplyQuote { kind, duration_ms, thumbhash, .. }`,
  `ReplyKind`.)*
- [x] 3.3 `cd app && flutter_rust_bridge_codegen generate` and commit the
  regenerated bindings. *(On `main`.)*
- [x] 3.4 Bridge tests pass. *(Covered by the core round-trip tests; the
  bridge audio tests on `main` are green.)*

## 4. App (app-ui: Reply with a voice message; Media reply preview)

- [x] 4.1 `app/lib/chat/composer.dart`: `_micShown` drops the `widget.reply == null`
  term (mic shows whenever the text field is empty). *(On `main`.)*
- [x] 4.2 Audio send passes the pending reply id (`chat_screen.dart`); the reply bar
  clears after sending, like a text reply. *(On `main`:
  `composer` passes `replyTo: widget.reply?.id`; `_sendAudio` clears `_reply`.)*
- [x] 4.3 `app/lib/chat/message_tile.dart` + reply bar: render the quote from
  `original_kind` — audio → mic glyph + duration + "Voice message"; image →
  ThumbHash thumbnail + caption; text → quoted text. Remove the `quote.isEmpty →
  unsupportedText` rule so a known media kind never shows the placeholder. *(On
  `main`: `_quoteBody` / `_replyPreview` switch on `reply.kind`; the placeholder
  is reserved for the `text`/unknown case only.)*
- [x] 4.4 Widget tests (`app/test/`): a voice reply preview renders a mic glyph +
  duration (reply bar and bubble, original present and absent); the mic stays while
  a reply is pending; text replies unchanged. *(Added:
  `app/test/chat/voice_reply_test.dart`, tagged
  `// spec: app-ui/reply-with-a-voice-message` and
  `// spec: app-ui/media-reply-preview`.)*

## 5. Validate / verify

- [x] 5.1 `cargo test --workspace`, `cargo clippy --workspace --all-targets -D
  warnings`, `cargo fmt --check`, `cd app && flutter analyze && flutter test`.
  *(`cargo fmt --check`, `flutter analyze` and `flutter test` (407 tests) re-run
  clean here. No Rust changed, so `cargo test`/`clippy` are inherited from `main`
  (CI-green); not re-run to avoid contending for the serialised build slot.)*
- [x] 5.2 `openspec validate voice-replies --strict` passes.
- [ ] 5.3 Simulator: swipe-reply a voice message → mic visible → record+send →
  recipient shows a voice reply quoting the voice original with a mic glyph +
  duration (coordinate with the live test session; serialise builds). *(Not run:
  manual on-device step needing a build slot + the live test session.)*
