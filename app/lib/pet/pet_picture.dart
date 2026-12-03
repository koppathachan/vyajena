// activity-pet: the pet as a picture (change `activity-pet-health`, design D12):
// the Profile tab's icon and the big picture in the Pet card at the top of the
// Profile screen, both in place of the user's avatar. The sprite is in the state the core
// derives; a dead pet is faded; with no pet yet the [fallback] (the avatar)
// shows.
import 'package:flutter/material.dart';

import '../core/core_service.dart';
import 'pet_model.dart';
import 'pet_sprite_view.dart';

/// The pet, [size] logical pixels square, or [fallback] when there is none.
/// [spriteKey] keys the sprite so each place can be found.
class PetPicture extends StatefulWidget {
  const PetPicture({
    super.key,
    required this.core,
    required this.fallback,
    required this.spriteKey,
    this.size = 32,
  });

  final CoreService core;
  final Widget fallback;
  final Key spriteKey;
  final double size;

  @override
  State<PetPicture> createState() => _PetPictureState();
}

class _PetPictureState extends State<PetPicture> {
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
      key: widget.spriteKey,
      sprite: sprite,
      size: widget.size,
    );
    return dead ? Opacity(opacity: 0.5, child: icon) : icon;
  }
}
