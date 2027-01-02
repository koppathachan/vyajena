// activity-pet: Pet card (change `activity-pet-health`, design D12). The first
// thing on the Profile tab, where the avatar used to be: the pet as a big
// picture (the core derives its state from activity and the app only paints
// it), its name and mood; there is no species or animation picker. A dead pet
// shows its death and a way to choose again; with no pet the [avatar] shows.
// Nudges are off until the user turns them on.
import 'package:flutter/material.dart';

import '../core/core_service.dart';
import '../app/arcade/motion.dart';
import '../app/arcade/tokens.dart';
import '../app/theme.dart';
import 'pet_model.dart';
import 'pet_picture.dart';
import 'pick_pet_screen.dart';

/// The Profile tab's pet card.
class PetCard extends StatefulWidget {
  const PetCard({super.key, required this.core, required this.avatar});

  final CoreService core;

  /// What the picture shows until there is a pet.
  final Widget avatar;

  @override
  State<PetCard> createState() => _PetCardState();
}

class _PetCardState extends State<PetCard> {
  static String _mood(PetAnimation a) => switch (a) {
    PetAnimation.idle => 'Doing fine',
    PetAnimation.happy => 'Happy',
    PetAnimation.hungry => 'Hungry: say something',
    PetAnimation.weak => 'Weak: they have been quiet',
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
    final children = <Widget>[
      Center(
        child: ArcadeFloat(
          distance: 4,
          round: true,
          child: PetPicture(
            core: widget.core,
            spriteKey: const Key('pet-sprite'),
            size: 160,
            fallback: widget.avatar,
          ),
        ),
      ),
      const SizedBox(height: 12),
    ];
    if (view == null || view.status == PetStatus.none || species == null) {
      children.addAll([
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
        Text(
          '${view.name} died of $how.',
          key: const Key('pet-died'),
          style: asTyped(context),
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
        Text(
          view.name ?? '',
          key: const Key('pet-name'),
          style: asTyped(context, text.titleMedium),
          textAlign: TextAlign.center,
        ),
        // The name sits where the user's avatar used to be, so mark it as the
        // pet's — not the user's own name (users confused the two).
        Text(
          'your pet',
          key: const Key('pet-caption'),
          style: text.labelSmall?.copyWith(
            color: Theme.of(context).colorScheme.outline,
          ),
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
        title: const Text('Nudges'),
        subtitle: const Text('Remind me when they need me'),
        value: model.nudgesOn,
        onChanged: (on) => model.setNudges(on),
      ),
      SwitchListTile(
        key: const Key('pet-sharing'),
        contentPadding: EdgeInsets.zero,
        title: const Text('Show my pet to others'),
        subtitle: const Text(
          'Members see how your pet is doing, so they know when you are slow '
          'to reply. Off: they see only its species and name.',
        ),
        value: model.sharingOn,
        onChanged: (on) => model.setSharing(on),
      ),
    ]);
    final column = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: children,
    );
    const key = Key('pet-card');
    // Without lines: plain on the page, like the rows of the other tabs.
    if (!context.look.boxes.drawsLines) return KeyedSubtree(key: key, child: column);
    return Card(
      key: key,
      child: Padding(padding: const EdgeInsets.all(16), child: column),
    );
  }
}
