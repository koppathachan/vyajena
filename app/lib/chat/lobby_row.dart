// app-ui: Lobby row styling (change lobby-distinct), in the Arcade look: the
// lobby is the system space, so its chat-list row carries a coral `#` tile, an
// italic name and a faint accent tint. Only the lobby. (The "system" pill was
// removed by change `chat-list-activity-order`: the row is distinct enough, and
// the lobby is no longer pinned, so it must be findable by its look.)
import 'package:flutter/material.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/balls.dart';
import '../app/arcade/tokens.dart';
import '../shell/avatars.dart';
import '../app/theme.dart';

/// The lobby's coral. A non-token accent on purpose (verified against the
/// Arcade tokens with the owner): it must read as "the lobby" at a glance, apart
/// from every per-user hashed avatar colour.
const lobbyTileColor = Color(0xFFE0675A);

/// The fixed subtitle of the lobby row (it shows no last-message preview). The
/// lobby is everyone on the server, not one named group, so the wording says so.
const lobbySubtitle = 'Everyone on this server';

/// The `#` hash tile that replaces the lobby's plain avatar: a bordered coral
/// square with a big hash and a drop-shadow, as wide as a [NameAvatar] of
/// [radius].
class LobbyHashTile extends StatelessWidget {
  const LobbyHashTile({super.key, this.radius = 22});

  final double radius;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final fills = context.arcade.fills;
    final round = context.look.boxes == BoxLook.round;
    if (context.arcade.people != null ||
        context.look.icons == IconLook.burn) {
      return NameAvatar(
        key: const Key('lobby-hash-tile'),
        name: '#',
        seed: 'lobby',
        icon: Icons.tag,
        radius: radius,
        burns: true,
      );
    }
    return Container(
      key: const Key('lobby-hash-tile'),
      width: radius * 2,
      height: radius * 2,
      alignment: Alignment.center,
      decoration: fills != null
          ? BoxDecoration(shape: BoxShape.circle, color: fills.avatar)
          : round
          ? ballDecoration(lobbyTileColor)
          : sketchBox(
              rough: context.arcade.rough,
              fill: lobbyTileColor,
              border: scheme.outline,
              width: context.arcade.lineWidth,
              shadow: 2 * context.arcade.shadowScale,
              shadowColor: scheme.shadow,
              seed: 41,
            ),
      child: Text(
        '#',
        style: TextStyle(
          fontFamily: labelFont(context.arcade),
          fontFamilyFallback: bodyFontFallback,
          shadows: const <Shadow>[],
          fontSize: radius * (fills != null ? 1 : 1.3),
          fontWeight: fills != null ? FontWeight.w600 : null,
          height: 1,
          color: fills != null
              ? context.arcade.text
              : round
              ? ballInk
              : Colors.white,
        ),
      ),
    );
  }
}
