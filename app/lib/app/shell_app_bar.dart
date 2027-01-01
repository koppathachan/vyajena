// The app bar every main screen shares: a title, the user this device
// belongs to, the connection indicator, and the screen's own actions.
import 'package:flutter/material.dart';

import '../core/core_service.dart';
import 'arcade/tokens.dart';
import 'connection_indicator.dart';
import 'page_bar.dart';
import 'theme.dart';

/// An app bar with [title], this device's user under it, the connection
/// indicator and [actions].
AppBar shellAppBar(
  CoreService core, {
  String title = 'Vyajena',
  List<Widget> actions = const [],
}) => pageBar(
  centerTitle: false,
  title: ValueListenableBuilder<UserRef?>(
    valueListenable: core.user,
    builder: (context, user, _) {
      final name = user == null
          ? null
          : Text(
              userText(user),
              overflow: context.arcade.bouncy ? TextOverflow.ellipsis : null,
              style: asTyped(context, Theme.of(context).textTheme.bodySmall),
            );
      // Bouncy Balls look: one line, for the thin bar.
      return context.arcade.bouncy
          ? Row(
              crossAxisAlignment: CrossAxisAlignment.baseline,
              textBaseline: TextBaseline.alphabetic,
              children: [
                Text(title),
                if (name != null) ...[
                  const SizedBox(width: 10),
                  Expanded(child: name),
                ],
              ],
            )
          : Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [Text(title), ?name],
            );
    },
  ),
  actions: [
    ConnectionIndicator(core: core),
    ...actions,
  ],
);

/// `user@server`.
String userText(UserRef user) => '${user.username}@${user.serverId}';
