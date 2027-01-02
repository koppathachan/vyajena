// app-shell: avatars. Nobody has a profile photo yet (a profile is a display
// name and an about text), so every avatar is a round monogram: the first
// letter of the name on a colour taken from the name. A photo can replace the
// monogram later without changing the callers.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/balls.dart';
import '../app/arcade/burning_icon.dart';
import '../app/arcade/cabinet.dart';
import '../app/arcade/tokens.dart';
import '../app/arcade/sketch.dart';
import '../app/theme.dart';

import '../core/core_service.dart';

/// The green of a presence dot for a user who set their status Online
/// (manual-presence: Presence indicator on avatars). Offline uses the theme's
/// `error` colour instead; an unknown status shows no dot.
const presenceOnlineColor = Color(0xFF34C759);

/// A presence dot's box. On a glossy ball it takes a rim of the page's colour,
/// or a green dot would vanish on a green ball.
Decoration presenceDotDecoration(
  BuildContext context, {
  required bool online,
  required int seed,
}) {
  final scheme = Theme.of(context).colorScheme;
  final fills = context.arcade.fills;
  if (fills != null) {
    // Calm states without lines: a round dot or a flat dash, not only a colour.
    return ShapeDecoration(
      shape: online ? const CircleBorder() : const FlatDashBorder(),
      color: online ? fills.online : scheme.error,
    );
  }
  final fill = online ? presenceOnlineColor : scheme.error;
  if (context.look.boxes == BoxLook.round) {
    return BoxDecoration(
      shape: BoxShape.circle,
      color: fill,
      border: Border.all(color: context.arcade.bg, width: 2),
    );
  }
  return sketchBox(
    rough: context.arcade.rough,
    fill: fill,
    border: scheme.outline,
    width: 1.5,
    seed: seed,
  );
}

/// A flat dash across the middle of its box.
class FlatDashBorder extends ShapeBorder {
  const FlatDashBorder();

  Path _dash(Rect rect) {
    final dash = Rect.fromCenter(
      center: rect.center,
      width: rect.width,
      height: rect.height * 0.45,
    );
    return Path()..addRRect(
      RRect.fromRectAndRadius(dash, Radius.circular(dash.height / 2)),
    );
  }

  @override
  EdgeInsetsGeometry get dimensions => EdgeInsets.zero;

  @override
  Path getInnerPath(Rect rect, {TextDirection? textDirection}) => _dash(rect);

  @override
  Path getOuterPath(Rect rect, {TextDirection? textDirection}) => _dash(rect);

  @override
  void paint(Canvas canvas, Rect rect, {TextDirection? textDirection}) {}

  @override
  ShapeBorder scale(double t) => this;
}

/// The monogram letter of [name]: its first letter or digit, upper-cased;
/// "?" for an empty name.
String monogram(String name) {
  for (final rune in name.trim().runes) {
    final char = String.fromCharCode(rune);
    if (RegExp(r'[\p{L}\p{N}]', unicode: true).hasMatch(char)) {
      return char.toUpperCase();
    }
  }
  return '?';
}

/// The fill of an avatar tile of [hue], within the hues the pack keeps to.
Color _tileColor(BuildContext context, double hue, double lightness) =>
    HSLColor.fromAHSL(
      1,
      (context.look.hueFrom + hue * context.look.hueSpan / 360) % 360,
      0.35,
      lightness,
    ).toColor();

/// A round avatar for [name]: a monogram on a colour derived from [seed]
/// (the name by default), so the same name always looks the same.
class NameAvatar extends StatelessWidget {
  const NameAvatar({
    super.key,
    required this.name,
    this.seed,
    this.radius = 22,
    this.icon,
    this.muted = false,
    this.shadow = 0,
    this.burns = false,
  });

  final String name;

  /// What the colour is derived from, when not [name].
  final String? seed;

  /// The size of the tile's hard drop-shadow (0: none).
  final double shadow;

  final double radius;

  /// An icon in place of the monogram (the lobby, a group).
  final IconData? icon;

  /// Greyed out (a closed chat).
  final bool muted;

  /// Whether flames burn in it in a pack whose icons burn (an icon in a list).
  final bool burns;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final hue = ((seed ?? name).hashCode.abs() % 360).toDouble();
    final base = _tileColor(context, hue, 0.42);
    final background = muted ? scheme.surfaceContainerHighest : base;
    final foreground = muted ? scheme.onSurfaceVariant : Colors.white;
    if (burns && !muted && context.look.icons == IconLook.burn) {
      return _burningTile(context);
    }
    if (context.look.boxes == BoxLook.round) {
      return _ball(
        context,
        ballColorFor(seed ?? name),
        icon != null
            ? Icon(icon, size: radius, color: muted ? foreground : ballInk)
            : _letter(context, muted ? foreground : ballInk),
      );
    }
    final fills = context.arcade.fills;
    if (fills != null) {
      final ink = muted ? scheme.onSurfaceVariant : context.arcade.text;
      return Container(
        width: radius * 2,
        height: radius * 2,
        alignment: Alignment.center,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          color: muted ? scheme.surfaceContainerHighest : fills.avatar,
        ),
        child: icon != null
            ? Icon(icon, size: radius, color: ink)
            : _letter(context, ink),
      );
    }
    final person = muted ? null : personColor(context.arcade, seed ?? name);
    if (person != null) return _cabinetTile(context, person);
    // A hand-drawn square, not a circle.
    return Container(
      width: radius * 2,
      height: radius * 2,
      alignment: Alignment.center,
      decoration: sketchBox(
        rough: context.arcade.rough,
        fill: background,
        border: scheme.outline,
        shadow: muted ? 0 : shadow,
        shadowColor: context.arcade.shadow,
        width: context.arcade.lineWidth,
        seed: sketchSeed(seed ?? name),
      ),
      child: icon != null
          ? Icon(icon, size: radius, color: foreground)
          : _letter(context, foreground),
    );
  }

  /// A tile on a dark screen with a lit line in the colour [person].
  Decoration _litBox(ArcadeTokens t, Color person) => sketchBox(
    rough: t.rough,
    fill: t.card,
    border: person,
    width: t.lineWidth,
  );

  /// Flames behind the mark (app-ui: Arcade fire).
  Widget _burningTile(BuildContext context) {
    final t = context.arcade;
    return DecoratedBox(
      decoration: _litBox(t, personColor(t, seed ?? name) ?? t.border),
      child: BurningIcon(
        size: radius * 2,
        seed: sketchSeed(seed ?? name),
        inset: t.lineWidth,
        child: icon != null
            ? Icon(
                icon,
                size: radius,
                color: Colors.white,
                shadows: markOutline,
              )
            : _letter(context, Colors.white, shadows: markOutline),
      ),
    );
  }

  /// Arcade look: lit lines on a dark screen.
  Widget _cabinetTile(BuildContext context, Color person) {
    return Container(
      width: radius * 2,
      height: radius * 2,
      alignment: Alignment.center,
      decoration: _litBox(context.arcade, person),
      child: icon != null
          ? Icon(icon, size: radius, color: person)
          : _letter(context, person),
    );
  }

  Widget _letter(
    BuildContext context,
    Color color, {
    List<Shadow> shadows = const [],
  }) => Text(
    monogram(name),
    // Explicit family and no shadow: an app-bar title's font and shadow must
    // not leak into the monogram.
    style: TextStyle(
      fontFamily: plainFont(context.arcade),
      fontFamilyFallback: bodyFontFallback,
      shadows: shadows,
      letterSpacing: 0,
      fontSize: radius * 0.9,
      fontWeight: context.look.body.boldest,
      color: color,
    ),
  );

  /// Bouncy Balls look: a glossy ball; a closed chat's has no gloss.
  Widget _ball(BuildContext context, Color color, Widget mark) => Container(
    width: radius * 2,
    height: radius * 2,
    alignment: Alignment.center,
    decoration: muted
        ? BoxDecoration(shape: BoxShape.circle, color: context.arcade.glass)
        : ballDecoration(color),
    child: mark,
  );
}

/// app-ui: Groups distinct from DMs; app-shell: Chats list. A group's avatar: a
/// people glyph (not a monogram letter) on a tile with a drop-shadow, over a
/// second tile peeking out behind it (a stack: several people), where a DM shows
/// one person's single letter tile.
class GroupAvatar extends StatelessWidget {
  const GroupAvatar({
    super.key,
    required this.name,
    required this.seed,
    this.radius = 22,
    this.muted = false,
    this.burns = false,
  });

  final String name;
  final String seed;
  final double radius;
  final bool muted;

  /// Whether flames burn in it in a pack whose icons burn.
  final bool burns;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final hue = (seed.hashCode.abs() % 360).toDouble();
    // The tile behind: the same hue turned a third of the way round.
    final back = muted
        ? scheme.surfaceContainerHighest
        : _tileColor(context, (hue + 120) % 360, 0.5);
    // Filled boxes: two fills of one colour would run together, so one circle; the
    // people glyph sets it apart from a person's letter.
    if (context.arcade.fills != null) {
      return NameAvatar(
        key: const Key('group-avatar'),
        name: name,
        radius: radius,
        icon: Icons.groups,
        muted: muted,
      );
    }
    final size = radius * 2;
    final inner = size - 7;
    return SizedBox(
      key: const Key('group-avatar'),
      width: size,
      height: size,
      child: Stack(
        children: [
          Positioned(
            right: 0,
            top: 0,
            child: Container(
              width: inner,
              height: inner,
              decoration: context.look.boxes != BoxLook.round
                  ? sketchBox(
                      rough: context.arcade.rough,
                      fill: back,
                      border: scheme.outline,
                      width: context.arcade.lineWidth,
                      seed: sketchSeed('back-$seed'),
                    )
                  : muted
                  ? BoxDecoration(
                      shape: BoxShape.circle,
                      color: context.arcade.glass,
                    )
                  : ballDecoration(ballColorFor(seed, next: true)),
            ),
          ),
          Positioned(
            left: 0,
            bottom: 0,
            child: NameAvatar(
              name: name,
              seed: seed,
              radius: inner / 2,
              icon: Icons.groups,
              shadow: 2,
              muted: muted,
              burns: burns,
            ),
          ),
        ],
      ),
    );
  }
}

/// A [NameAvatar] with a small manual-presence dot for [user]
/// (manual-presence: Presence indicator on avatars). Green when the user set
/// Online, the theme's `error` colour when Offline, and **no dot** when the
/// status is unknown (never guess a colour). A `null` [user] — the lobby or a
/// group, which has no single owner — shows the plain avatar with no dot.
class PresenceAvatar extends StatefulWidget {
  const PresenceAvatar({
    super.key,
    required this.core,
    required this.user,
    required this.name,
    this.seed,
    this.radius = 22,
    this.icon,
    this.muted = false,
    this.dotOnTop = false,
    this.burns = false,
  });

  final CoreService core;

  /// The user the avatar is for, or `null` for a group/lobby (no dot).
  final UserRef? user;
  final String name;
  final String? seed;
  final double radius;
  final IconData? icon;
  final bool muted;

  /// Put the dot at the top-right instead of the bottom-right (the Contacts
  /// row keeps the bottom-right corner for its ADMIN tag).
  final bool dotOnTop;

  /// Whether flames burn in it in a pack whose icons burn.
  final bool burns;

  @override
  State<PresenceAvatar> createState() => _PresenceAvatarState();
}

class _PresenceAvatarState extends State<PresenceAvatar> {
  PresenceStatus _status = PresenceStatus.unknown;
  StreamSubscription<CoreEvent>? _subscription;

  @override
  void initState() {
    super.initState();
    if (widget.user != null) {
      _subscription = widget.core.events.listen(_onEvent);
      _load();
    }
  }

  @override
  void didUpdateWidget(PresenceAvatar old) {
    super.didUpdateWidget(old);
    if (_key(old.user) != _key(widget.user)) {
      _status = PresenceStatus.unknown;
      _subscription?.cancel();
      _subscription = null;
      if (widget.user != null) {
        _subscription = widget.core.events.listen(_onEvent);
        _load();
      }
    }
  }

  @override
  void dispose() {
    _subscription?.cancel();
    super.dispose();
  }

  static String? _key(UserRef? user) =>
      user == null ? null : '${user.username}@${user.serverId}';

  void _onEvent(CoreEvent event) {
    if (event case CoreEvent_PresenceChanged(
      :final user,
    ) when user != null && _key(user) == _key(widget.user)) {
      _load();
    }
  }

  Future<void> _load() async {
    final user = widget.user;
    if (user == null) return;
    try {
      final status = await widget.core.presenceOf(user);
      if (mounted) setState(() => _status = status);
    } on Object {
      // Leave the last known value; the dot is not critical.
    }
  }

  @override
  Widget build(BuildContext context) {
    final avatar = NameAvatar(
      name: widget.name,
      seed: widget.seed,
      radius: widget.radius,
      icon: widget.icon,
      muted: widget.muted,
      burns: widget.burns,
    );
    if (widget.user == null || _status == PresenceStatus.unknown) {
      return avatar;
    }
    final online = _status == PresenceStatus.online;
    final dotSize = (widget.radius * 0.5).clamp(8.0, 14.0);
    return Stack(
      clipBehavior: Clip.none,
      children: [
        avatar,
        Positioned(
          right: -1,
          top: widget.dotOnTop ? -1 : null,
          bottom: widget.dotOnTop ? null : -1,
          child: Container(
            key: const Key('presence-dot'),
            width: dotSize,
            height: dotSize,
            decoration: presenceDotDecoration(
              context,
              online: online,
              seed: sketchSeed('dot-${widget.seed ?? widget.name}'),
            ),
          ),
        ),
      ],
    );
  }
}
