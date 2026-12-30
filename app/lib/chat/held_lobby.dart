// admin-recovery: Admin re-key forces peer re-trust (change `invite-proof`). The
// admin's key changed, so this phone stays out of their lobby until the user
// compared the admin's safety number.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/shell_app_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import '../members/safety_number.dart';

String heldLobbyText(String admin) =>
    "$admin's key has changed. That happens when the admin gets a new phone, "
    'and also when somebody pretends to be the admin. Compare their safety '
    'number. Until then their lobby and their messages wait.';

/// The held lobby's question, or nothing.
class HeldLobbyCard extends StatefulWidget {
  const HeldLobbyCard({super.key, required this.core, this.otherwise});

  final CoreService core;

  /// Shown while no lobby is held.
  final Widget? otherwise;

  @override
  State<HeldLobbyCard> createState() => _HeldLobbyCardState();
}

class _HeldLobbyCardState extends State<HeldLobbyCard> {
  UserRef? _admin;
  bool _busy = false;
  String? _error;
  StreamSubscription<CoreEvent>? _subscription;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_LobbyHeld || event is CoreEvent_JoinedGroup) {
        _load();
      }
    });
    _load();
  }

  @override
  void dispose() {
    _subscription?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final admin = await widget.core.heldAdmin();
      if (mounted) setState(() => _admin = admin);
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    }
  }

  Future<void> _refuse(UserRef admin) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.core.refuseHeldAdmin(admin);
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
    await _load();
  }

  @override
  Widget build(BuildContext context) {
    final admin = _admin;
    if (admin == null) return widget.otherwise ?? const SizedBox.shrink();
    return Card.outlined(
      key: const Key('held-lobby'),
      margin: const EdgeInsets.all(16),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(heldLobbyText(userText(admin)), style: asTyped(context)),
            if (_error case final error?)
              Text(
                error,
                style: asTyped(
                  context,
                  TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
            const SizedBox(height: 8),
            OverflowBar(
              alignment: MainAxisAlignment.end,
              spacing: 8,
              children: [
                TextButton(
                  key: const Key('held-refuse'),
                  onPressed: _busy ? null : () => _refuse(admin),
                  child: const Text('Stay out'),
                ),
                FilledButton(
                  key: const Key('held-compare'),
                  onPressed: _busy
                      ? null
                      : () async {
                          await compareSafetyNumber(
                            context,
                            widget.core,
                            admin,
                            userText(admin),
                          );
                          await _load();
                        },
                  child: const Text('Compare numbers'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
