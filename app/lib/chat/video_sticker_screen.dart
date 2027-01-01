// app-ui: Make a video sticker. The user picks one clip, chooses where the 3
// seconds start, sees them loop, and sends the sticker or keeps it. The phone
// reads the frames and the core encodes them.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show Uint8List;

import '../app/errors.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import 'sticker_library.dart';
import 'sticker_preview.dart';
import 'sticker_screens.dart';
import 'sticker_sound.dart';
import 'sticker_text.dart';
import 'video_plugins.dart';
import 'voice_plugins.dart' show VoiceScope;

const unreadableClipText = 'That clip could not be read. Try another one.';

/// Lets the user pick a clip and make a sticker of it; [send] sends the sticker
/// to the open chat. The private copy of the clip is gone when this returns.
Future<void> makeVideoSticker(
  BuildContext context,
  StickerClips clips,
  Future<void> Function(ClipFrames frames) send,
) async {
  final path = await clips.pick();
  if (path == null) return;
  try {
    if (!context.mounted) return;
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) =>
            VideoStickerScreen(clips: clips, path: path, send: send),
      ),
    );
  } finally {
    await clips.discard(path);
  }
}

class VideoStickerScreen extends StatefulWidget {
  const VideoStickerScreen({
    super.key,
    required this.clips,
    required this.path,
    required this.send,
  });

  final StickerClips clips;
  final String path;
  final Future<void> Function(ClipFrames frames) send;

  @override
  State<VideoStickerScreen> createState() => _VideoStickerScreenState();
}

class _VideoStickerScreenState extends State<VideoStickerScreen> {
  /// What is shown and would be sent; null until read, and when it cannot be.
  ClipFrames? _frames;
  Duration _clip = Duration.zero;
  Duration _start = Duration.zero;
  bool _reading = false;
  bool _busy = false;
  bool _saved = false;
  StickerWords? _words;

  /// Off at first, so nobody sends a voice by mistake (app-ui: Keep the sound of a
  /// clip).
  bool _keepSound = false;
  int _restarts = 0;
  StickerSound? _sounds;
  String? _error;

  /// Counts the reads, so an older one that ends late is dropped.
  int _read = 0;

  @override
  void initState() {
    super.initState();
    unawaited(_readFrames());
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sounds ??= StickerSound(VoiceScope.of(context).newMixingPlayer)
      ..addListener(_soundChanged);
  }

  @override
  void dispose() {
    _sounds?.dispose();
    super.dispose();
  }

  /// The pictures start over with the sound.
  void _soundChanged() => setState(() {
    if (_sounds?.current != null) _restarts++;
  });

  Future<void> _hear(Uint8List sound) async {
    try {
      await _sounds?.toggle(
        0,
        () => widget.clips.soundFile(widget.path, sound),
      );
    } catch (_) {
      if (mounted) setState(() => _error = "Couldn't play the sound.");
    }
  }

  void _keep(bool keep, Uint8List sound) {
    setState(() {
      _keepSound = keep;
      _saved = false;
    });
    unawaited(keep ? _hear(sound) : _sounds?.stop());
  }

  Future<void> _readFrames() async {
    final read = ++_read;
    unawaited(_sounds?.stop());
    setState(() {
      _reading = true;
      _error = null;
    });
    ClipFrames? frames;
    try {
      frames = await widget.clips.frames(widget.path, _start);
    } catch (_) {
      frames = null;
    }
    if (!mounted || read != _read) return;
    setState(() {
      _reading = false;
      _saved = false;
      _frames = frames;
      _clip = frames?.clip ?? _clip;
      _error = frames == null ? unreadableClipText : null;
    });
  }

  Future<void> _run(Future<void> Function(ClipFrames frames) action) async {
    final frames = _frames;
    if (frames == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await _sounds?.stop();
      final text = await _words?.layer(frames.edge);
      await action(frames.finished(text: text, sound: _keepSound));
    } on StickerSaveException catch (error) {
      _error = error.reason == StickerSaveError.full
          ? fullLibraryText
          : badStickerText;
    } catch (error) {
      _error = errorText(error);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _send() => _run((frames) async {
    final navigator = Navigator.of(context);
    await widget.send(frames);
    if (mounted) navigator.pop();
  });

  Future<void> _save() => _run((frames) async {
    await StickerLibraryScope.of(context).saveVideo(frames);
    _saved = true;
  });

  Widget _loop(ClipFrames frames) => StickerLoop(
    rgba: frames.rgba,
    edge: frames.edge,
    count: frames.count,
    fps: videoStickerFps,
    restarts: _restarts,
  );

  Future<void> _write(ClipFrames frames) async {
    await _sounds?.stop();
    if (!mounted) return;
    final words = await editStickerText(
      context,
      preview: _loop(frames),
      words: _words,
    );
    if (words == null || !mounted) return;
    setState(() {
      _words = words.isEmpty ? null : words;
      _saved = false;
    });
  }

  static String _time(Duration at) =>
      '${at.inMinutes}:${(at.inSeconds % 60).toString().padLeft(2, '0')}';

  @override
  Widget build(BuildContext context) {
    final latest = _clip - videoStickerDuration;
    final part = '${_time(_start)} to ${_time(_start + videoStickerDuration)}';
    final frames = _frames;
    final ready = frames != null && !_reading && !_busy;
    final sound = frames?.sound;
    final heard = _keepSound && ready ? sound : null;
    return PopScope(
      canPop: !_busy,
      child: Scaffold(
        key: const Key('video-sticker'),
        appBar: pageBar(
          leading: CloseButton(
            key: const Key('video-sticker-close'),
            onPressed: _busy ? null : () => Navigator.of(context).pop(),
          ),
          title: const Text('Video sticker'),
        ),
        body: SafeArea(
          top: false,
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Expanded(
                  child: Center(
                    child: ConstrainedBox(
                      // Its own pixels, as in the chat (app-ui: Play a video
                      // sticker).
                      constraints: BoxConstraints(
                        maxWidth: math.min(
                          stickerSide,
                          videoStickerEdge /
                              MediaQuery.devicePixelRatioOf(context),
                        ),
                      ),
                      child: Stack(
                        alignment: Alignment.center,
                        children: [
                          if (frames != null)
                            Opacity(
                              opacity: _reading ? 0.35 : 1,
                              child: Semantics(
                                image: true,
                                label: 'Preview of the sticker',
                                onTapHint: heard == null ? null : 'hear it',
                                child: GestureDetector(
                                  onTap: heard == null
                                      ? null
                                      : () => _hear(heard),
                                  child: Stack(
                                    alignment: Alignment.bottomRight,
                                    children: [
                                      StickerWordsOver(
                                        key: const Key('video-sticker-preview'),
                                        words: _words,
                                        child: _loop(frames),
                                      ),
                                      if (sound != null && _keepSound)
                                        SoundMark(on: _sounds?.current != null),
                                    ],
                                  ),
                                ),
                              ),
                            ),
                          if (_reading || _busy)
                            const CircularProgressIndicator(),
                        ],
                      ),
                    ),
                  ),
                ),
                if (_error case final error?)
                  Padding(
                    padding: const EdgeInsets.only(top: 12),
                    child: Semantics(
                      liveRegion: true,
                      child: Text(
                        error,
                        key: const Key('video-sticker-error'),
                        textAlign: TextAlign.center,
                        style: asTyped(
                          context,
                          TextStyle(color: Theme.of(context).colorScheme.error),
                        ),
                      ),
                    ),
                  ),
                if (latest > Duration.zero) ...[
                  const SizedBox(height: 12),
                  Text(
                    part,
                    key: const Key('video-sticker-part'),
                    textAlign: TextAlign.center,
                  ),
                  Slider(
                    key: const Key('video-sticker-start'),
                    value: _start.inMilliseconds.toDouble(),
                    max: latest.inMilliseconds.toDouble(),
                    semanticFormatterCallback: (_) => part,
                    onChanged: _busy
                        ? null
                        : (ms) => setState(
                            () => _start = Duration(milliseconds: ms.round()),
                          ),
                    onChangeEnd: (_) => _readFrames(),
                  ),
                ],
                if (sound != null)
                  SwitchListTile(
                    key: const Key('video-sticker-sound'),
                    contentPadding: EdgeInsets.zero,
                    title: const Text('Keep sound'),
                    value: _keepSound,
                    onChanged: ready ? (keep) => _keep(keep, sound) : null,
                  ),
                const SizedBox(height: 12),
                OutlinedButton.icon(
                  key: const Key('write-on-video-sticker'),
                  onPressed: ready ? () => _write(frames) : null,
                  icon: const Icon(Icons.title),
                  label: Text(stickerTextLabel(_words)),
                ),
                const SizedBox(height: 8),
                OutlinedButton.icon(
                  key: const Key('save-video-sticker'),
                  onPressed: ready && !_saved ? _save : null,
                  icon: Icon(
                    _saved ? Icons.check : Icons.bookmark_add_outlined,
                  ),
                  label: Text(_saved ? savedStickerText : 'Add to my stickers'),
                ),
                const SizedBox(height: 8),
                FilledButton.icon(
                  key: const Key('send-video-sticker'),
                  onPressed: ready ? _send : null,
                  icon: const Icon(Icons.send),
                  label: const Text('Send'),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
