// activity-pet: the app-side holder of the pet the core derives (change
// `activity-pet-health`). It polls `petState`, keeps the nudge toggle, and
// raises the opt-in local nudges. It holds no pet logic: every state, death
// and timing comes from the core.
import 'dart:async';

import 'package:flutter/widgets.dart';

import '../core/core_service.dart';
import '../push/push_platform.dart';

/// How often the pet is re-read while the app is in front.
const kPetPoll = Duration(seconds: 30);

/// The pet as the core last said, and what the user can do about it.
class PetModel extends ChangeNotifier {
  PetModel({required this.core, this.push, this.pollEvery = kPetPoll});

  final CoreService core;

  /// The phone's local notifications; null in tests that do not need them.
  final PushPlatformApi? push;
  final Duration pollEvery;

  /// The pet; null until the first read.
  PetView? view;

  /// Whether pet nudges are on (off until the user turns them on).
  bool nudgesOn = false;

  /// Whether other members see this pet's mood (off until the user turns it on).
  bool sharingOn = false;

  /// The user chose "Later" on the death screen; reset when the pet lives.
  bool deathDismissed = false;

  bool _active = true;
  bool _busy = false;
  bool _disposed = false;
  Timer? _timer;
  AppLifecycleListener? _lifecycle;

  /// Starts polling and following the app's lifecycle.
  void start() {
    _timer = Timer.periodic(pollEvery, (_) => refresh());
    _lifecycle = AppLifecycleListener(
      onResume: _resumed,
      onInactive: () => unawaited(_leaving()),
    );
    unawaited(refresh());
  }

  /// Whether the user must pick a pet before anything else.
  bool get mustPick => view?.status == PetStatus.none;

  /// Whether the pick screen shows over the app: no pet, or a dead one the
  /// user has not put off.
  bool get pickShown =>
      mustPick || (view?.status == PetStatus.dead && !deathDismissed);

  /// Reads the pet from the core.
  Future<void> refresh() async {
    if (_busy || _disposed) return;
    _busy = true;
    try {
      final next = await core.petState(_active);
      final on = await core.petNotifications();
      final sharing = await core.petSharing();
      if (_disposed) return;
      final before = view;
      view = next;
      nudgesOn = on;
      sharingOn = sharing;
      if (next.status == PetStatus.alive) deathDismissed = false;
      _nudge(before, next);
      notifyListeners();
    } catch (_) {
      // The core is not ready (or stopped): the next poll tries again.
    } finally {
      _busy = false;
    }
  }

  /// Picks the pet's species and name (the core checks the name).
  Future<void> pick(PetSpecies species, String name) async {
    await core.pickPet(species, name);
    deathDismissed = false;
    await refresh();
  }

  /// Puts off choosing again after a death.
  void dismissDeath() {
    deathDismissed = true;
    notifyListeners();
  }

  /// Turns nudges on or off (asks the phone's permission when turning on).
  Future<void> setNudges(bool on) async {
    await core.setPetNotifications(on);
    nudgesOn = on;
    notifyListeners();
    if (on) {
      await push?.ensurePermission();
    } else {
      await push?.cancelPetNudge();
    }
  }

  /// Lets other members see the pet's mood, or stops showing it.
  Future<void> setSharing(bool on) async {
    await core.setPetSharing(on);
    sharingOn = on;
    notifyListeners();
    await refresh();
  }

  void _resumed() {
    _active = true;
    unawaited(push?.cancelPetNudge());
    unawaited(refresh());
  }

  /// The app leaves the screen: schedule the nudge for the day the pet turns
  /// hungry from inactivity, the one thing nobody is awake to see.
  Future<void> _leaving() async {
    _active = false;
    final api = push;
    final current = view;
    if (api == null ||
        !nudgesOn ||
        current == null ||
        current.status != PetStatus.alive) {
      return;
    }
    final at = await core.petHungryAt();
    if (at != null && at.isAfter(DateTime.now())) {
      await api.schedulePetNudge(at, '${current.name} is getting hungry.');
    }
  }

  void _nudge(PetView? before, PetView next) {
    final api = push;
    if (api == null || !nudgesOn || before == null) return;
    final name = next.name ?? 'Your pet';
    if (next.status == PetStatus.dead && before.status == PetStatus.alive) {
      final how = next.deathCause == PetDeathCause.overfeeding
          ? 'overfeeding'
          : 'hunger';
      unawaited(api.showPetNudge('$name died of $how.'));
      return;
    }
    if (next.status != PetStatus.alive ||
        before.status != PetStatus.alive ||
        next.animation == before.animation) {
      return;
    }
    final text = switch (next.animation) {
      PetAnimation.hungry => '$name is getting hungry.',
      PetAnimation.weak => '$name is weak. Say hello soon.',
      PetAnimation.critical => '$name is in danger. Say hello now.',
      PetAnimation.overfed => '$name is overfed. Give them a rest.',
      _ => null,
    };
    if (text != null) unawaited(api.showPetNudge(text));
  }

  @override
  void dispose() {
    _disposed = true;
    _timer?.cancel();
    _lifecycle?.dispose();
    super.dispose();
  }
}

/// Gives the screens below the home shell the [PetModel].
class PetScope extends InheritedNotifier<PetModel> {
  const PetScope({super.key, required PetModel model, required super.child})
    : super(notifier: model);

  /// The model, or null where no [PetScope] sits above (widget tests of a
  /// single screen).
  static PetModel? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<PetScope>()?.notifier;

  static PetModel of(BuildContext context) {
    final scope = context.dependOnInheritedWidgetOfExactType<PetScope>();
    assert(scope != null, 'no PetScope above this widget');
    return scope!.notifier!;
  }
}
