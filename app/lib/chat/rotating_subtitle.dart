// app-shell: Chats list. The inline subtitle of an open DM whose peer set an
// `about`: it opens on the last-message preview, then — on a per-row timer —
// cross-fades to the `about` and back, repeating. Presentation only: it never
// reorders a row and never touches the row's time or unread count.
import 'dart:async';
import 'dart:math';

import 'package:flutter/material.dart';

import '../app/arcade/motion.dart';

/// How long a row waits before its first switch, as (min, max) — tuning values
/// from the demo, drawn per row so rows do not flip in unison.
const rotateInitialDelay = (
  min: Duration(seconds: 2),
  max: Duration(seconds: 6),
);

/// How long a row stays on each side after the first switch, as (min, max).
const rotateInterval = (min: Duration(seconds: 4), max: Duration(seconds: 8));

/// The cross-fade between the preview and the `about`.
const rotateFade = Duration(milliseconds: 220);

/// Alternates [preview] and [about], starting on [preview]. [seed] (the row's
/// chat id) staggers the timing of one row from the next's.
class RotatingSubtitle extends StatefulWidget {
  const RotatingSubtitle({
    super.key,
    required this.preview,
    required this.about,
    required this.seed,
  });

  final Widget preview;
  final Widget about;
  final int seed;

  @override
  State<RotatingSubtitle> createState() => _RotatingSubtitleState();
}

class _RotatingSubtitleState extends State<RotatingSubtitle> {
  late final Random _random = Random(widget.seed * 7919 + 13);
  Timer? _timer;
  bool _showAbout = false;

  @override
  void initState() {
    super.initState();
    _schedule(rotateInitialDelay.min, rotateInitialDelay.max);
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  void _schedule(Duration min, Duration max) {
    final span = max.inMilliseconds - min.inMilliseconds;
    final wait = min + Duration(milliseconds: _random.nextInt(span + 1));
    _timer = Timer(wait, () {
      if (!mounted) return;
      setState(() => _showAbout = !_showAbout);
      _schedule(rotateInterval.min, rotateInterval.max);
    });
  }

  @override
  Widget build(BuildContext context) => AnimatedSwitcher(
    duration: reducedMotion(context) ? Duration.zero : rotateFade,
    layoutBuilder: (current, previous) => Stack(
      alignment: Alignment.centerLeft,
      children: [...previous, ?current],
    ),
    child: KeyedSubtree(
      key: ValueKey(_showAbout),
      child: _showAbout ? widget.about : widget.preview,
    ),
  );
}
