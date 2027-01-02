// app-ui: In-app message cue. The short banner shown while the app is in front
// for a message in a chat that is not on screen: one per chat at a time, gone
// after a few seconds, a tap opens that chat.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/tokens.dart';
import '../app/theme.dart';
import 'notification_service.dart';

/// How long a banner stays.
const kCueBannerTime = Duration(seconds: 4);

/// The banners now showing, one per chat (the newest message replaces it).
class CueBanners extends ChangeNotifier {
  final Map<int, InAppCue> _cues = {};
  final Map<int, Timer> _timers = {};

  List<InAppCue> get cues => _cues.values.toList();

  void show(InAppCue cue) {
    _cues[cue.chatId] = cue;
    _timers[cue.chatId]?.cancel();
    _timers[cue.chatId] = Timer(kCueBannerTime, () => dismiss(cue.chatId));
    notifyListeners();
  }

  void dismiss(int chatId) {
    _timers.remove(chatId)?.cancel();
    if (_cues.remove(chatId) != null) notifyListeners();
  }

  @override
  void dispose() {
    for (final t in _timers.values) {
      t.cancel();
    }
    super.dispose();
  }
}

/// Lays the banners over [child] at the top; [onOpen] gets the tapped chat.
class CueBannerOverlay extends StatelessWidget {
  const CueBannerOverlay({
    super.key,
    required this.banners,
    required this.onOpen,
    required this.child,
  });

  final CueBanners banners;
  final void Function(int chatId) onOpen;
  final Widget child;

  @override
  Widget build(BuildContext context) => Stack(
    children: [
      child,
      ListenableBuilder(
        listenable: banners,
        builder: (context, _) => Positioned(
          top: 0,
          left: 0,
          right: 0,
          child: SafeArea(
            child: Column(
              children: [
                for (final cue in banners.cues)
                  _Banner(
                    key: ValueKey('cue-${cue.chatId}'),
                    cue: cue,
                    onTap: () {
                      banners.dismiss(cue.chatId);
                      onOpen(cue.chatId);
                    },
                  ),
              ],
            ),
          ),
        ),
      ),
    ],
  );
}

class _Banner extends StatelessWidget {
  const _Banner({super.key, required this.cue, required this.onTap});

  final InAppCue cue;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.fromLTRB(12, 6, 12, 0),
    child: Material(
      elevation: context.arcade.fills != null ? 0 : 6,
      shape: !context.look.boxes.drawsLines
          ? RoundedRectangleBorder(borderRadius: BorderRadius.circular(12))
          : ArcadeBorder(
              color: context.arcade.border,
              width: context.arcade.lineWidth,
              rough: context.arcade.rough,
              seed: 53,
            ),
      color: Theme.of(context).colorScheme.inverseSurface,
      child: InkWell(
        customBorder: !context.look.boxes.drawsLines
            ? RoundedRectangleBorder(borderRadius: BorderRadius.circular(12))
            : null,
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      cue.sender,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: asTyped(
                        context,
                        TextStyle(
                          fontWeight: FontWeight.bold,
                          color: Theme.of(context).colorScheme.onInverseSurface,
                        ),
                      ),
                    ),
                    Text(
                      cue.text,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: asTyped(
                        context,
                        TextStyle(
                          color: Theme.of(context).colorScheme.onInverseSurface,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    ),
  );
}
