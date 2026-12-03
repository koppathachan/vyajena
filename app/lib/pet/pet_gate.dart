// app-ui: Pick-a-pet screen. Puts the pick screen over the app while the user
// has no pet (blocking) or the pet has died (they may put it off), and gives
// the screens below the pet model.
import 'package:flutter/material.dart';

import '../core/core_service.dart';
import '../push/push_platform.dart';
import 'pet_model.dart';
import 'pick_pet_screen.dart';

class PetGate extends StatefulWidget {
  const PetGate({
    super.key,
    required this.core,
    required this.child,
    this.push,
  });

  final CoreService core;
  final Widget child;
  final PushPlatformApi? push;

  @override
  State<PetGate> createState() => _PetGateState();
}

class _PetGateState extends State<PetGate> {
  late final PetModel _model = PetModel(core: widget.core, push: widget.push)
    ..start();

  @override
  void dispose() {
    _model.dispose();
    super.dispose();
  }

  String? _diedNotice(PetView view) {
    if (view.status != PetStatus.dead) return null;
    final how = view.deathCause == PetDeathCause.overfeeding
        ? 'overfeeding'
        : 'hunger';
    return '${view.name} died of $how. Choose a new pet.';
  }

  @override
  Widget build(BuildContext context) {
    return PetScope(
      model: _model,
      child: ListenableBuilder(
        listenable: _model,
        builder: (context, _) {
          final view = _model.view;
          final shown = _model.pickShown && view != null;
          return Stack(
            children: [
              Offstage(offstage: shown, child: widget.child),
              if (shown)
                Positioned.fill(
                  child: PickPetScreen(
                    key: const Key('pet-gate-pick'),
                    core: widget.core,
                    model: _model,
                    diedNotice: _diedNotice(view),
                    onLater: view.status == PetStatus.dead
                        ? _model.dismissDeath
                        : null,
                  ),
                ),
            ],
          );
        },
      ),
    );
  }
}
