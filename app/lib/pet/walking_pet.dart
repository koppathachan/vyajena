// app-ui: Pets walk. Under Arcade Max a pet walks to and fro: a friend's at the
// end of their row, the user's own in the top bar.
import 'package:flutter/material.dart';

import '../app/arcade/moving_background.dart';
import '../core/core_service.dart';
import 'pet_model.dart';
import 'pet_picture.dart';

/// How long a pet stands at each end of its walk, in seconds.
const double petRest = 1;

/// Where a pet is on its walk of [distance] points after [seconds], at [speed]
/// points a second: how far along, whether it walks right now, and whether it
/// looks to the right.
({double at, bool walks, bool right}) petWalk(
  double seconds, {
  required double distance,
  required double speed,
}) {
  final leg = distance / speed;
  final t = seconds % (2 * (leg + petRest));
  return switch (t) {
    _ when t < leg => (at: t * speed, walks: true, right: true),
    _ when t < leg + petRest => (at: distance, walks: false, right: true),
    _ when t < 2 * leg + petRest => (
      at: distance - (t - leg - petRest) * speed,
      walks: true,
      right: false,
    ),
    _ => (at: 0, walks: false, right: false),
  };
}

/// Walks [pet], [size] points wide, to and fro across [width] points: whole
/// points at a time, with a small hop at every other step. [phase] (0..1) sets
/// neighbours apart. It stands at the start when nothing may move.
class WalkingPet extends StatelessWidget {
  const WalkingPet({
    super.key,
    required this.width,
    required this.size,
    required this.pet,
    this.speed = 14,
    this.phase = 0,
  });

  final double width;
  final double size;
  final double speed;
  final double phase;

  /// The pet; told whether its own frames may play.
  final Widget Function(bool moves) pet;

  @override
  Widget build(BuildContext context) {
    final distance = width - size;
    return SizedBox(
      width: width,
      height: size,
      child: MayMove(
        builder: (context, moves) {
          if (!moves || distance <= 0) {
            return Align(alignment: Alignment.centerLeft, child: pet(moves));
          }
          final child = pet(true);
          return RepaintBoundary(
            child: ListenableBuilder(
              listenable: spriteClock,
              child: child,
              builder: (context, child) {
                final walk = petWalk(
                  spriteClock.seconds + phase * 20,
                  distance: distance,
                  speed: speed,
                );
                final hop = walk.walks && spriteClock.steps ~/ 2 % 2 == 1;
                return Align(
                  alignment: Alignment.topLeft,
                  child: Transform.translate(
                    offset: Offset(walk.at.roundToDouble(), hop ? -1 : 0),
                    child: Transform.flip(flipX: walk.right, child: child),
                  ),
                );
              },
            ),
          );
        },
      ),
    );
  }
}

/// How large the pet in the top bar is.
const double barPetSize = 40;

/// How fast an unwell pet walks, beside a well one.
const double unwellPace = 0.5;

/// The user's own pet in the room a top bar leaves beside its title. One that is
/// not well walks slowly in its state, a dead one lies there; nothing without a
/// pet or the room.
class BarPet extends StatelessWidget {
  const BarPet({super.key, required this.core});

  final CoreService core;

  @override
  Widget build(BuildContext context) {
    final view = PetScope.maybeOf(context)?.view;
    if (view == null || view.status == PetStatus.none || view.species == null) {
      return const SizedBox.shrink();
    }
    final well = switch (view.animation) {
      null ||
      PetAnimation.idle ||
      PetAnimation.happy ||
      PetAnimation.sleeping => true,
      _ => false,
    };
    Widget picture() => PetPicture(
      core: core,
      spriteKey: const Key('bar-pet'),
      size: barPetSize,
      fallback: const SizedBox.shrink(),
    );
    return ExcludeSemantics(
      child: LayoutBuilder(
        builder: (context, room) => room.maxWidth < barPetSize
            ? const SizedBox.shrink()
            : view.status == PetStatus.alive
            ? WalkingPet(
                width: room.maxWidth,
                size: barPetSize,
                speed: well ? 24 : 24 * unwellPace,
                pet: (_) => picture(),
              )
            : Align(
                alignment: Alignment.centerRight,
                widthFactor: 1,
                heightFactor: 1,
                child: picture(),
              ),
      ),
    );
  }
}
