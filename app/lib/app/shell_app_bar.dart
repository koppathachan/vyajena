// The app bar every main screen shares: a title, the user this device
// belongs to, the connection indicator, and the screen's own actions.
import 'package:flutter/material.dart';

import '../core/core_service.dart';
import '../pet/walking_pet.dart';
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
          : _besidePet(
              context,
              core,
              Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [Text(title), ?name],
              ),
            );
    },
  ),
  actions: [
    ConnectionIndicator(core: core),
    ...actions,
  ],
);

/// Arcade Max: the user's pet walks in the room beside the [title].
Widget _besidePet(BuildContext context, CoreService core, Widget title) =>
    !context.arcade.cabinet
    ? title
    : LayoutBuilder(
        builder: (context, room) => Row(
          children: [
            ConstrainedBox(
              constraints: BoxConstraints(maxWidth: room.maxWidth),
              child: title,
            ),
            Expanded(
              child: Padding(
                padding: const EdgeInsets.only(left: 12),
                child: BarPet(core: core),
              ),
            ),
          ],
        ),
      );

/// `user@server`.
String userText(UserRef user) => '${user.username}@${user.serverId}';
