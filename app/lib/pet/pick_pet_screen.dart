// app-ui: Pick-a-pet screen (change `activity-pet-health`). Blocks the app
// until the user chooses a species and types a name; the core checks the name
// and keeps the choice until the pet dies.
import 'package:flutter/material.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/tokens.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import 'pet_model.dart';
import 'pet_sprite_view.dart';

/// How many characters a pet's name may have (the core enforces the same).
const kPetNameMax = 20;

/// The screen that asks for a pet's species and name.
class PickPetScreen extends StatefulWidget {
  const PickPetScreen({
    super.key,
    required this.core,
    required this.model,
    this.diedNotice,
    this.onLater,
  });

  final CoreService core;
  final PetModel model;

  /// Shown above the choice when a pet has just died ("Noodle died of
  /// hunger.").
  final String? diedNotice;

  /// Offered after a death: put the choice off. Null means it is blocking.
  final VoidCallback? onLater;

  @override
  State<PickPetScreen> createState() => _PickPetScreenState();
}

class _PickPetScreenState extends State<PickPetScreen> {
  PetSpecies _species = PetSpecies.raccoon;
  final _name = TextEditingController();
  bool _busy = false;
  String? _error;

  static String _label(PetSpecies s) => switch (s) {
    PetSpecies.raccoon => 'Raccoon',
    PetSpecies.axolotl => 'Axolotl',
    PetSpecies.canary => 'Canary',
  };

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  bool get _valid {
    final n = _name.text.trim();
    return n.isNotEmpty && n.length <= kPetNameMax;
  }

  Future<void> _confirm() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.model.pick(_species, _name.text);
      if (mounted && Navigator.of(context).canPop()) {
        Navigator.of(context).pop();
      }
    } catch (error) {
      if (mounted) setState(() => _error = 'Could not choose that pet.');
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return Scaffold(
      key: const Key('pick-pet-screen'),
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(24),
          children: [
            Text('Choose your pet', style: text.headlineSmall),
            const SizedBox(height: 8),
            if (widget.diedNotice != null) ...[
              Text(
                widget.diedNotice!,
                key: const Key('pick-pet-died'),
                style: asTyped(context),
              ),
              const SizedBox(height: 8),
            ],
            const Text(
              'They show how you use the chat: not too quiet, not too chatty. '
              'You choose once, and again only if they die.',
            ),
            const SizedBox(height: 16),
            Row(
              children: [
                for (final species in PetSpecies.values)
                  Expanded(
                    child: InkWell(
                      key: Key('pick-species-${species.name}'),
                      onTap: () => setState(() => _species = species),
                      child: Card(
                        color:
                            context.arcade.fills != null && species == _species
                            ? Theme.of(context).colorScheme.primary
                            : null,
                        shape: context.arcade.fills != null
                            ? RoundedRectangleBorder(
                                borderRadius: BorderRadius.circular(context.arcade.radius!),
                              )
                            : context.look.boxes == BoxLook.round
                            ? RoundedRectangleBorder(
                                borderRadius: BorderRadius.circular(8),
                                side: BorderSide(
                                  width: species == _species ? 3 : 1,
                                  color: species == _species
                                      ? Theme.of(context).colorScheme.primary
                                      : Theme.of(context).colorScheme.outline,
                                ),
                              )
                            : ArcadeBorder(
                                width: species == _species ? 3 : 1,
                                color: species == _species
                                    ? Theme.of(context).colorScheme.primary
                                    : Theme.of(context).colorScheme.outline,
                                rough: context.arcade.rough,
                                seed: species.index,
                              ),
                        child: Padding(
                          padding: const EdgeInsets.all(8),
                          child: Column(
                            children: [
                              PetSpriteView(
                                sprite: widget.core.petSprite(
                                  species,
                                  PetAnimation.idle,
                                ),
                                size: 80,
                              ),
                              Text(_label(species)),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
            const SizedBox(height: 16),
            TextField(
              key: const Key('pick-pet-name'),
              controller: _name,
              maxLength: kPetNameMax,
              textCapitalization: TextCapitalization.words,
              decoration: const InputDecoration(labelText: 'Name'),
              onChanged: (_) => setState(() {}),
            ),
            if (_error != null) Text(_error!, style: asTyped(context)),
            const SizedBox(height: 16),
            FilledButton(
              key: const Key('pick-pet-confirm'),
              onPressed: _valid && !_busy ? _confirm : null,
              child: const Text('Choose'),
            ),
            if (widget.onLater != null)
              TextButton(
                key: const Key('pick-pet-later'),
                onPressed: widget.onLater,
                child: const Text('Later'),
              ),
          ],
        ),
      ),
    );
  }
}
