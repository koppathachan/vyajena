// activity-pet: the pet as the Profile tab's icon (change `activity-pet-health`,
// design D12). The same sprite the Pet card paints, in the state the core
// derives; a dead pet is faded and still; with no pet yet the [fallback]
// (the user's avatar) shows.
import 'package:flutter/material.dart';

import '../core/core_service.dart';
import 'pet_model.dart';
import 'pet_sprite_view.dart';

/// The pet, [size] logical pixels square, or [fallback] when there is none.
class PetTabIcon extends StatefulWidget {
  const PetTabIcon({
    super.key,
    required this.core,
    required this.fallback,
    this.size = 32,
  });

  final CoreService core;
  final Widget fallback;
  final double size;

  @override
  State<PetTabIcon> createState() => _PetTabIconState();
}

class _PetTabIconState extends State<PetTabIcon> {
  (PetSpecies, PetAnimation)? _spriteKey;
  PetSprite? _sprite;

  PetSprite _spriteFor(PetSpecies species, PetAnimation animation) {
    final key = (species, animation);
    if (_spriteKey != key) {
      _spriteKey = key;
      _sprite = widget.core.petSprite(species, animation);
    }
    return _sprite!;
  }

  @override
  Widget build(BuildContext context) {
    final view = PetScope.maybeOf(context)?.view;
    final species = view?.species;
    if (view == null || view.status == PetStatus.none || species == null) {
      return widget.fallback;
    }
    final dead = view.status == PetStatus.dead;
    final sprite = _spriteFor(
      species,
      dead ? PetAnimation.sleeping : (view.animation ?? PetAnimation.idle),
    );
    final icon = PetSpriteView(
      key: const Key('tab-pet'),
      sprite: sprite,
      size: widget.size,
    );
    return dead ? Opacity(opacity: 0.5, child: icon) : icon;
  }
}
