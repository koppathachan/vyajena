// app-ui: Other members' pets show in lists (change
// `activity-pet-visible-to-others`). A member's pet as a small indicator: the
// species sprite inside a ring tinted by the coarse band, moving with it, but
// only for a member who shares their pet (change `pet-optin-sharing`); without
// that, just the sprite at rest. Never the fullness or any count.
import 'package:flutter/material.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/sketch.dart';
import '../app/arcade/tokens.dart';
import '../core/core_service.dart';
import 'pet_sprite_view.dart';

/// The ring colour for [band].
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

/// Another member's pet, [size] logical pixels square.
class MemberPetIndicator extends StatefulWidget {
  const MemberPetIndicator({
    super.key,
    required this.core,
    required this.pet,
    this.size = 28,
  });

  final CoreService core;
  final MemberPetView pet;
  final double size;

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
    final sprite = PetSpriteView(
      sprite: _spriteFor(pet),
      size: widget.size * 0.78,
      animate: band != null && !dead,
    );
    if (band == null) {
      return Semantics(
        label: pet.name,
        child: SizedBox(
          width: widget.size,
          height: widget.size,
          child: Center(child: sprite),
        ),
      );
    }
    final colour = petBandColor(band);
    return Semantics(
      label: '${pet.name}, ${petBandLabel(band)}',
      child: Container(
        width: widget.size,
        height: widget.size,
        alignment: Alignment.center,
        decoration: context.arcade.lineless
            ? BoxDecoration(
                shape: BoxShape.circle,
                color: colour.withValues(alpha: 0.18),
                border: context.arcade.calm != null
                    ? null
                    : Border.all(color: colour, width: 1.5),
              )
            : sketchBox(
                fill: colour.withValues(alpha: 0.18),
                border: colour,
                width: 1.5,
                rough: context.arcade.rough,
                seed: sketchSeed(pet.name),
              ),
        child: dead ? Opacity(opacity: 0.5, child: sprite) : sprite,
      ),
    );
  }
}
