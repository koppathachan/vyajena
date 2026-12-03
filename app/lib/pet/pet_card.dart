// activity-pet: Pet card. The activity pet on the Profile tab: the species
// and the animation are picked here until the core derives the pet's state
// from activity (a later change); the art and timing come from the core.
import 'package:flutter/material.dart';

import '../core/core_service.dart';
import 'pet_sprite_view.dart';

/// The Profile tab's pet card.
class PetCard extends StatefulWidget {
  const PetCard({super.key, required this.core});

  final CoreService core;

  @override
  State<PetCard> createState() => _PetCardState();
}

class _PetCardState extends State<PetCard> {
  PetSpecies _species = PetSpecies.raccoon;
  PetAnimation _animation = PetAnimation.idle;
  late PetSprite _sprite = widget.core.petSprite(_species, _animation);

  void _show({PetSpecies? species, PetAnimation? animation}) {
    setState(() {
      _species = species ?? _species;
      _animation = animation ?? _animation;
      _sprite = widget.core.petSprite(_species, _animation);
    });
  }

  static String _label(PetAnimation a) => switch (a) {
    PetAnimation.idle => 'Idle',
    PetAnimation.happy => 'Happy',
    PetAnimation.hungry => 'Hungry',
    PetAnimation.weak => 'Weak',
    PetAnimation.critical => 'Critical',
    PetAnimation.overfed => 'Overfed',
    PetAnimation.sleeping => 'Sleeping',
  };

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return Card(
      key: const Key('pet-card'),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text('Activity pet', style: text.titleSmall),
            const SizedBox(height: 12),
            Center(
              child: PetSpriteView(
                key: const Key('pet-sprite'),
                sprite: _sprite,
                size: 160,
              ),
            ),
            const SizedBox(height: 12),
            SegmentedButton<PetSpecies>(
              key: const Key('pet-species'),
              showSelectedIcon: false,
              segments: const [
                ButtonSegment(
                  value: PetSpecies.raccoon,
                  label: Text('Raccoon', key: Key('pet-species-raccoon')),
                ),
                ButtonSegment(
                  value: PetSpecies.axolotl,
                  label: Text('Axolotl', key: Key('pet-species-axolotl')),
                ),
              ],
              selected: {_species},
              onSelectionChanged: (picked) => _show(species: picked.first),
            ),
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final a in PetAnimation.values)
                  ChoiceChip(
                    key: Key('pet-animation-${a.name}'),
                    label: Text(_label(a)),
                    selected: a == _animation,
                    onSelected: (_) => _show(animation: a),
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
