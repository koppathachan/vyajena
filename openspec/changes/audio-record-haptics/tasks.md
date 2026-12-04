## 1. Proto / contract

- [ ] 1.1 None — confirm no `.proto`, `protocol/`, server or core change; the haptics
  are a client-only call on the existing record start/stop paths.

## 2. App (UI)

- [ ] 2.1 `chat/composer.dart` / `chat/voice_plugins.dart`: emit
  `HapticFeedback.mediumImpact` on the record-start path.
- [ ] 2.2 Emit a lighter haptic tick (e.g. `HapticFeedback.selectionClick` /
  `lightImpact`) on every record-stop path — explicit release and the `voiceLimit`
  auto-stop.
- [ ] 2.3 Ensure the haptic call does not gate or delay capture start/stop.

## 3. Tests

- [ ] 3.1 App widget test: starting a recording triggers a start haptic and stopping
  (release and auto-stop) triggers a stop haptic, via a fake `HapticFeedback` channel
  (`// spec: audio-messages/voice-recording-haptics`).
- [ ] 3.2 App widget test: the encoded clip the composer hands the core is unchanged
  with haptics enabled (`// spec: audio-messages/voice-recording-haptics`).

## 4. Docs

- [ ] 4.1 Note the record-start/stop haptics where the voice composer is documented.
