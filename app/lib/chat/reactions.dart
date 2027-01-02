// pet-reactions: Picking and showing reactions. The seven poses at the top of
// a message's long-press sheet, drawn with the user's own pet, and the
// reactions at rest under the message, grouped by pet and pose. The core owns the art and says who
// reacted with what.
import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/tokens.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import '../pet/pet_sprite_view.dart';

/// How many groups of reactions show under a message before "+N".
const shownReactions = 5;

/// The pose a double tap on a message reacts with (pet-reactions: Double tap to
/// react).
const doubleTapReaction = ReactionPose.heart;

/// The [people] who reacted with the same [pose] and the same pet, shown as
/// one pet with their number.
class ReactionGroup {
  ReactionGroup(this.species, this.pose);

  final PetSpecies? species;
  final ReactionPose pose;
  final List<ReactionView> people = [];

  /// Whether the user is one of them.
  bool get own => people.any((r) => r.own);
}

/// [reactions] grouped by pet and pose, in the order the groups began.
List<ReactionGroup> groupsOf(List<ReactionView> reactions) {
  final groups = <(PetSpecies?, ReactionPose), ReactionGroup>{};
  for (final r in reactions) {
    groups
        .putIfAbsent((
          r.species,
          r.pose,
        ), () => ReactionGroup(r.species, r.pose))
        .people
        .add(r);
  }
  return groups.values.toList();
}

/// Those of [groups] that show under the message: the first ones, with the
/// user's own in the last place when it came later.
List<ReactionGroup> shownOf(List<ReactionGroup> groups) {
  final shown = groups.take(shownReactions).toList();
  if (shown.any((g) => g.own)) return shown;
  final own = groups.where((g) => g.own).firstOrNull;
  if (own != null) shown.last = own;
  return shown;
}

/// The name of [pose], for screen readers only.
String reactionLabel(ReactionPose pose) => switch (pose) {
  ReactionPose.thumbsUp => 'Thumbs up',
  ReactionPose.heart => 'Heart',
  ReactionPose.laughing => 'Laughing',
  ReactionPose.surprised => 'Surprised',
  ReactionPose.sad => 'Sad',
  ReactionPose.prayingHands => 'Praying hands',
  ReactionPose.angry => 'Angry',
};

/// The name of [species], in the list.
String _speciesLabel(PetSpecies species) => switch (species) {
  PetSpecies.raccoon => 'Raccoon',
  PetSpecies.axolotl => 'Axolotl',
  PetSpecies.canary => 'Canary',
};

/// [species] at rest in [pose], [size] logical pixels square; a paw while the
/// species is not known.
class ReactionPet extends StatefulWidget {
  const ReactionPet({
    super.key,
    required this.core,
    required this.species,
    required this.pose,
    required this.size,
  });

  final CoreService core;
  final PetSpecies? species;
  final ReactionPose pose;
  final double size;

  @override
  State<ReactionPet> createState() => _ReactionPetState();
}

class _ReactionPetState extends State<ReactionPet> {
  PetSprite? _sprite;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(ReactionPet old) {
    super.didUpdateWidget(old);
    if (old.species != widget.species || old.pose != widget.pose) _load();
  }

  void _load() {
    final species = widget.species;
    _sprite = species == null
        ? null
        : widget.core.reactionSprite(species, widget.pose);
  }

  @override
  Widget build(BuildContext context) => switch (_sprite) {
    final PetSprite sprite => PetSpriteView(
      sprite: sprite,
      size: widget.size,
      animate: false,
    ),
    null => SizedBox.square(
      dimension: widget.size,
      child: Icon(Icons.pets, size: widget.size * 0.7),
    ),
  };
}

/// The outline of a pose: in the mention colour when it is the user's own, else
/// not visible, so nothing moves when it is picked. Never a background, but under
/// Calm, which has no outlines.
Decoration _outline(BuildContext context, {required bool marked}) {
  final arcade = context.arcade;
  // Filled boxes: a fill in place of the outline.
  if (arcade.fills != null) {
    return BoxDecoration(
      borderRadius: BorderRadius.circular(arcade.radius!),
      color: marked ? arcade.button : arcade.glass,
    );
  }
  final color = marked ? arcade.mention : Colors.transparent;
  return arcade.look.boxes == BoxLook.round
      ? BoxDecoration(
          borderRadius: BorderRadius.circular(12),
          border: Border.all(color: color, width: 1.5),
        )
      : sketchBox(
          border: color,
          width: 1.5,
          rough: arcade.rough,
          seed: 47,
        );
}

/// The seven poses in the user's own pet, the [current] one marked.
class ReactionPicker extends StatelessWidget {
  const ReactionPicker({
    super.key,
    required this.core,
    required this.species,
    required this.current,
    required this.onPick,
  });

  final CoreService core;

  /// The user's own pet; null draws paws.
  final PetSpecies? species;
  final ReactionPose? current;
  final void Function(ReactionPose pose) onPick;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(8, 12, 8, 4),
      child: Row(
        children: [
          for (final pose in ReactionPose.values)
            Expanded(
              child: Semantics(
                button: true,
                selected: pose == current,
                label: reactionLabel(pose),
                excludeSemantics: true,
                onTap: () => onPick(pose),
                child: InkWell(
                  key: ValueKey('react-${pose.name}'),
                  onTap: () => onPick(pose),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(vertical: 8),
                    child: Center(
                      heightFactor: 1,
                      child: Container(
                        padding: const EdgeInsets.all(2),
                        decoration: _outline(context, marked: pose == current),
                        child: ReactionPet(
                          core: core,
                          species: species,
                          pose: pose,
                          size: 28,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// The reactions under a message, grouped; a tap lists who reacted with what.
class ReactionStrip extends StatelessWidget {
  const ReactionStrip({
    super.key,
    required this.core,
    required this.reactions,
    required this.nameOf,
  });

  final CoreService core;
  final List<ReactionView> reactions;
  final String Function(UserRef user) nameOf;

  void _list(BuildContext context) => showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    builder: (context) => SafeArea(
      child: ListView(
        shrinkWrap: true,
        children: [
          for (final r in reactions)
            ListTile(
              key: ValueKey('reactor-${r.user.username}@${r.user.serverId}'),
              leading: Semantics(
                label: reactionLabel(r.pose),
                child: ReactionPet(
                  core: core,
                  species: r.species,
                  pose: r.pose,
                  size: 28,
                ),
              ),
              title: Text(nameOf(r.user), style: asTyped(context)),
              subtitle: switch (r.species) {
                final PetSpecies species => Text(_speciesLabel(species)),
                null => null,
              },
            ),
        ],
      ),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final arcade = context.arcade;
    final count = Theme.of(
      context,
    ).textTheme.labelMedium?.copyWith(color: arcade.text);
    final groups = shownOf(groupsOf(reactions));
    final more =
        reactions.length - groups.fold(0, (n, g) => n + g.people.length);
    return InkWell(
      onTap: () => _list(context),
      child: Wrap(
        spacing: 4,
        runSpacing: 4,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          for (final group in groups)
            Semantics(
              container: true,
              excludeSemantics: true,
              label:
                  '${group.people.map((r) => nameOf(r.user)).join(', ')}: '
                  '${reactionLabel(group.pose)}',
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
                decoration: _outline(context, marked: group.own),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    IconTheme.merge(
                      data: IconThemeData(color: arcade.text),
                      child: ReactionPet(
                        core: core,
                        species: group.species,
                        pose: group.pose,
                        size: 18,
                      ),
                    ),
                    const SizedBox(width: 4),
                    Text(
                      '${group.people.length}',
                      style: arcade.fills != null && group.own
                          ? count?.copyWith(color: arcade.onButton)
                          : count,
                    ),
                  ],
                ),
              ),
            ),
          if (more > 0) Text('+$more', style: count),
        ],
      ),
    );
  }
}

/// What a double tap on a message does.
void reactToDoubleTap(void Function(ReactionPose pose) onReact) {
  unawaited(HapticFeedback.lightImpact().catchError((Object _) {}));
  onReact(doubleTapReaction);
}

/// Reacts with [doubleTapReaction] on a double tap on [child]; does nothing
/// while [onReact] is null.
///
/// It counts plain taps, because a double-tap recognizer would hold back every
/// link and button in [child] until the second tap could no longer come
/// (pet-reactions: Single taps are not delayed).
class DoubleTapToReact extends StatefulWidget {
  const DoubleTapToReact({
    super.key,
    required this.onReact,
    required this.child,
  });

  final void Function(ReactionPose pose)? onReact;
  final Widget child;

  @override
  State<DoubleTapToReact> createState() => _DoubleTapToReactState();
}

class _DoubleTapToReactState extends State<DoubleTapToReact> {
  Offset? _first;
  Timer? _timeout;

  void _forget() {
    _timeout?.cancel();
    _first = null;
  }

  void _tap(TapUpDetails details) {
    final first = _first;
    final at = details.globalPosition;
    _forget();
    if (first != null && (at - first).distance <= kDoubleTapSlop) {
      final onReact = widget.onReact;
      if (onReact != null) reactToDoubleTap(onReact);
      return;
    }
    _first = at;
    _timeout = Timer(kDoubleTapTimeout, _forget);
  }

  @override
  void dispose() {
    _timeout?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => GestureDetector(
    excludeFromSemantics: true,
    onTapUp: widget.onReact == null ? null : _tap,
    child: widget.child,
  );
}
