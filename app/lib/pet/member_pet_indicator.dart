// app-ui: Other members' pets show in lists (change
// `activity-pet-visible-to-others`). A member's pet as a small indicator: the
// species sprite on a patch tinted by the coarse band, or under a health bar,
// as the pack says, moving with it, but
// only for a member who shares their pet (change `pet-optin-sharing`); without
// that, just the sprite at rest. Never the fullness or any count.
import 'package:flutter/material.dart';

import '../app/arcade/motion.dart';
import '../app/arcade/tokens.dart';
import '../core/core_service.dart';
import 'pet_health_bar.dart';
import 'pet_sprite_view.dart';
import 'walking_pet.dart';

/// The tint for [band].
Color petBandColor(PetBand band) => switch (band) {
  PetBand.healthy => const Color(0xFF2E9E5B),
  PetBand.hungry => const Color(0xFFE0A030),
  PetBand.weak => const Color(0xFFD04040),
  PetBand.overfed => const Color(0xFF8E5BD0),
  PetBand.dead => const Color(0xFF8A8A8A),
};

/// A short word for [band], for the member profile and screen readers.
String petBandLabel(PetBand band) => switch (band) {
  PetBand.healthy => 'doing well',
  PetBand.hungry => 'hungry',
  PetBand.weak => 'weak',
  PetBand.overfed => 'overfed',
  PetBand.dead => 'gone',
};

/// The resting animation whose first frame shows [band].
PetAnimation petRestingAnimation(PetBand band) => switch (band) {
  PetBand.healthy => PetAnimation.idle,
  PetBand.hungry => PetAnimation.hungry,
  PetBand.weak => PetAnimation.weak,
  PetBand.overfed => PetAnimation.overfed,
  PetBand.dead => PetAnimation.sleeping,
};

/// How much wider a pet's place is when it walks.
const double petWalkRoom = 20;

/// Another member's pet, [size] logical pixels square.
class MemberPetIndicator extends StatefulWidget {
  const MemberPetIndicator({
    super.key,
    required this.core,
    required this.pet,
    this.size = 28,
    this.walks = false,
  });

  final CoreService core;
  final MemberPetView pet;
  final double size;

  /// Whether it walks to and fro in a pack whose pets walk (at the end of a row).
  final bool walks;

  @override
  State<MemberPetIndicator> createState() => _MemberPetIndicatorState();
}

class _MemberPetIndicatorState extends State<MemberPetIndicator> {
  (PetSpecies, PetBand?)? _key;
  PetSprite? _sprite;

  PetSprite _spriteFor(MemberPetView pet) {
    final key = (pet.species, pet.band);
    if (_key != key) {
      _key = key;
      _sprite = widget.core.petSprite(
        pet.species,
        pet.band == null ? PetAnimation.idle : petRestingAnimation(pet.band!),
      );
    }
    return _sprite!;
  }

  @override
  Widget build(BuildContext context) {
    final pet = widget.pet;
    final band = pet.band;
    final dead = band == PetBand.dead;
    final size = widget.size * 0.78;
    final drawn = _spriteFor(pet);
    final walks = widget.walks && context.look.petsWalk && !dead;
    final well = band == null || band == PetBand.healthy;
    final width = walks ? widget.size + petWalkRoom : widget.size;
    final sprite = walks
        ? WalkingPet(
            width: width,
            size: size,
            phase: floatPhase(pet.name),
            speed: well ? 14 : 14 * unwellPace,
            pet: (moves) =>
                PetSpriteView(sprite: drawn, size: size, animate: moves),
          )
        : PetSpriteView(
            sprite: drawn,
            size: size,
            animate: band != null && !dead,
          );
    if (band == null) {
      return Semantics(
        label: pet.name,
        child: SizedBox(
          width: width,
          height: widget.size,
          child: Center(child: sprite),
        ),
      );
    }
    final shown = dead ? Opacity(opacity: 0.5, child: sprite) : sprite;
    final label = '${pet.name}, ${petBandLabel(band)}';
    if (context.look.petState == PetStateLook.healthBar) {
      return Semantics(
        label: label,
        child: SizedBox(
          width: width,
          height: widget.size,
          child: Column(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              PetHealthBar(band: band, width: widget.size),
              shown,
            ],
          ),
        ),
      );
    }
    final tint = petBandColor(band).withValues(alpha: 0.18);
    return Semantics(
      label: label,
      child: Container(
        width: width,
        height: widget.size,
        alignment: Alignment.center,
        decoration: !context.look.boxes.drawsLines
            ? BoxDecoration(shape: BoxShape.circle, color: tint)
            : BoxDecoration(color: tint),
        child: shown,
      ),
    );
  }
}
