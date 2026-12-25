// pet-reactions: Picking and showing reactions. The seven poses at the top of
// a message's long-press sheet, drawn with the user's own pet, and the
// reactors' pets at rest under the message. The core owns the art and says who
// reacted with what.
import 'package:flutter/material.dart';

import '../app/arcade/tokens.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import '../pet/pet_sprite_view.dart';

/// How many reactions show under a message before "+N".
const shownReactions = 5;

/// Those of [reactions] that show under the message: the first ones, with the
/// user's own in the last place when it came later.
List<ReactionView> shownOf(List<ReactionView> reactions) {
  final shown = reactions.take(shownReactions).toList();
  if (shown.any((r) => r.own)) return shown;
  final own = reactions.where((r) => r.own).firstOrNull;
  if (own != null) shown.last = own;
  return shown;
}

/// The name of [pose], under it in the picker and in the list.
String reactionLabel(ReactionPose pose) => switch (pose) {
  ReactionPose.love => 'Love',
  ReactionPose.yay => 'Yay',
  ReactionPose.haha => 'Haha',
  ReactionPose.aww => 'Aww',
  ReactionPose.hmm => 'Hmm',
  ReactionPose.argh => 'Argh',
  ReactionPose.zzz => 'Zzz',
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

/// The box of one reaction: round under Bouncy Balls, square elsewhere, with a
/// line in the mention colour around the user's own.
BoxDecoration _box(BuildContext context, {required bool marked}) {
  final arcade = context.arcade;
  return BoxDecoration(
    color: marked
        ? Color.alphaBlend(arcade.mention.withValues(alpha: 0.25), arcade.card)
        : arcade.card,
    borderRadius: BorderRadius.circular(arcade.bouncy ? 12 : 0),
    border: marked
        ? Border.all(color: arcade.mention, width: 2)
        : arcade.bouncy
        ? null
        : Border.all(color: arcade.border.withValues(alpha: 0.4)),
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
    final label = Theme.of(context).textTheme.labelSmall;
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
                    padding: const EdgeInsets.symmetric(vertical: 4),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Container(
                          padding: const EdgeInsets.all(2),
                          decoration: pose == current
                              ? _box(context, marked: true)
                              : null,
                          child: ReactionPet(
                            core: core,
                            species: species,
                            pose: pose,
                            size: 28,
                          ),
                        ),
                        const SizedBox(height: 2),
                        FittedBox(
                          fit: BoxFit.scaleDown,
                          child: Text(reactionLabel(pose), style: label),
                        ),
                      ],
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

/// The reactors' pets under a message; a tap lists who reacted with what.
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
              leading: ReactionPet(
                core: core,
                species: r.species,
                pose: r.pose,
                size: 28,
              ),
              title: Text(nameOf(r.user), style: asTyped(context)),
              subtitle: switch (r.species) {
                final PetSpecies species => Text(_speciesLabel(species)),
                null => null,
              },
              trailing: Text(reactionLabel(r.pose)),
            ),
        ],
      ),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final arcade = context.arcade;
    final more = reactions.length - shownReactions;
    return InkWell(
      onTap: () => _list(context),
      child: Wrap(
        spacing: 4,
        runSpacing: 4,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          for (final r in shownOf(reactions))
            Semantics(
              container: true,
              label: '${nameOf(r.user)}: ${reactionLabel(r.pose)}',
              child: Container(
                padding: const EdgeInsets.all(2),
                decoration: _box(context, marked: r.own),
                child: IconTheme.merge(
                  data: IconThemeData(color: arcade.text),
                  child: ReactionPet(
                    core: core,
                    species: r.species,
                    pose: r.pose,
                    size: 18,
                  ),
                ),
              ),
            ),
          if (more > 0)
            Text(
              '+$more',
              style: Theme.of(
                context,
              ).textTheme.labelMedium?.copyWith(color: arcade.text),
            ),
        ],
      ),
    );
  }
}
