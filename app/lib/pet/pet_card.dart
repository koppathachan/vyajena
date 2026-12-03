// activity-pet: Pet card (change `activity-pet-health`). The activity pet on
// the Profile tab: the core derives its state from activity and the card only
// paints it, with its name; there is no species or animation picker. A dead
// pet shows its death and a way to choose again. Nudges are off until the user
// turns them on.
import 'package:flutter/material.dart';

import '../core/core_service.dart';
import 'pet_model.dart';
import 'pet_sprite_view.dart';
import 'pick_pet_screen.dart';

/// The Profile tab's pet card.
class PetCard extends StatefulWidget {
  const PetCard({super.key, required this.core});

  final CoreService core;

  @override
  State<PetCard> createState() => _PetCardState();
}

class _PetCardState extends State<PetCard> {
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

  static String _mood(PetAnimation a) => switch (a) {
    PetAnimation.idle => 'Doing fine',
    PetAnimation.happy => 'Happy',
    PetAnimation.hungry => 'Hungry: say something',
    PetAnimation.weak => 'Weak: it has been quiet',
    PetAnimation.critical => 'In danger: say hello now',
    PetAnimation.overfed => 'Overfed: ease off',
    PetAnimation.sleeping => 'Sleeping',
  };

  void _pickAgain(PetModel model) {
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => PickPetScreen(core: widget.core, model: model),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final model = PetScope.of(context);
    final text = Theme.of(context).textTheme;
    final view = model.view;
    final species = view?.species;
    final children = <Widget>[Text('Activity pet', style: text.titleSmall)];
    if (view == null || view.status == PetStatus.none || species == null) {
      children.addAll([
        const SizedBox(height: 12),
        Text(
          view == null ? 'Looking for your pet…' : 'You have no pet yet.',
          key: const Key('pet-empty'),
        ),
        if (view != null)
          TextButton(
            key: const Key('pet-pick'),
            onPressed: () => _pickAgain(model),
            child: const Text('Choose a pet'),
          ),
      ]);
    } else if (view.status == PetStatus.dead) {
      final how = view.deathCause == PetDeathCause.overfeeding
          ? 'overfeeding'
          : 'hunger';
      children.addAll([
        const SizedBox(height: 12),
        Center(
          child: Opacity(
            opacity: 0.5,
            child: PetSpriteView(
              key: const Key('pet-sprite'),
              sprite: _spriteFor(species, PetAnimation.sleeping),
              size: 160,
            ),
          ),
        ),
        const SizedBox(height: 12),
        Text(
          '${view.name} died of $how.',
          key: const Key('pet-died'),
          textAlign: TextAlign.center,
        ),
        TextButton(
          key: const Key('pet-pick-again'),
          onPressed: () => _pickAgain(model),
          child: const Text('Choose a new pet'),
        ),
      ]);
    } else {
      final animation = view.animation ?? PetAnimation.idle;
      children.addAll([
        const SizedBox(height: 12),
        Center(
          child: PetSpriteView(
            key: const Key('pet-sprite'),
            sprite: _spriteFor(species, animation),
            size: 160,
          ),
        ),
        const SizedBox(height: 12),
        Text(
          view.name ?? '',
          key: const Key('pet-name'),
          style: text.titleMedium,
          textAlign: TextAlign.center,
        ),
        Text(
          _mood(animation),
          key: const Key('pet-mood'),
          textAlign: TextAlign.center,
        ),
      ]);
    }
    children.addAll([
      const SizedBox(height: 8),
      SwitchListTile(
        key: const Key('pet-nudges'),
        contentPadding: EdgeInsets.zero,
        title: const Text('Pet notifications'),
        subtitle: const Text('A nudge when your pet needs you'),
        value: model.nudgesOn,
        onChanged: (on) => model.setNudges(on),
      ),
    ]);
    return Card(
      key: const Key('pet-card'),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: children,
        ),
      ),
    );
  }
}
