// app-shell: Channels tab; A new channel shows a dot (change
// `channels-tab-and-cards`). What the phone's bottom bar and the desktop rail
// need to know about Channels: whether to show the destination, and whether it
// has a dot.
import 'dart:async';

import 'package:flutter/material.dart';

import '../core/core_service.dart';

/// Whether Channels is shown and has a dot, kept up to date from the core.
class ChannelsTabModel extends ChangeNotifier {
  ChannelsTabModel(this._core) {
    _subscription = _core.events.listen((event) {
      if (event is CoreEvent_ChatsChanged) refresh();
    });
    // What the server knows is learned on connecting.
    _core.connection.addListener(refresh);
    refresh();
  }

  final CoreService _core;
  late final StreamSubscription<CoreEvent> _subscription;
  bool _shown = false;
  bool _dot = false;
  bool _disposed = false;

  /// Whether the Channels destination is there.
  bool get shown => _shown;

  /// Whether it has a dot: a channel the user has not had in view.
  bool get dot => _dot;

  /// Reads both again.
  Future<void> refresh() async {
    final (shown, dot) = await (
      _core.showsChannels(),
      _core.hasUnseenChannel(),
    ).wait;
    if (_disposed || (shown == _shown && dot == _dot)) return;
    _shown = shown;
    _dot = dot;
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _subscription.cancel();
    _core.connection.removeListener(refresh);
    super.dispose();
  }
}

/// The Channels icon, with a dot when there is a new channel.
class ChannelsTabIcon extends StatelessWidget {
  const ChannelsTabIcon({super.key, required this.dot});

  final bool dot;

  @override
  Widget build(BuildContext context) => Badge(
    key: const Key('channels-dot'),
    isLabelVisible: dot,
    child: Icon(Icons.tag, semanticLabel: dot ? 'New channel' : null),
  );
}
