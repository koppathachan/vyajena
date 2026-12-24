// app-ui: This device was removed — set up again. On the core's `Removed`
// event (device-identity: Device revocation) the app swaps the chat for this
// screen: a clear notice that this device was removed from the group and a
// single Set up again action. The local history is NOT wiped until the user
// taps Set up again (which calls `core.logout()` — the local wipe — and returns
// to onboarding), so cached history stays readable until then (design D3).
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/shell_app_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// Shown when this device was removed from the group.
class RemovedScreen extends StatefulWidget {
  const RemovedScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<RemovedScreen> createState() => _RemovedScreenState();
}

class _RemovedScreenState extends State<RemovedScreen> {
  bool _busy = false;

  /// Set up again: wipe this device locally and return to onboarding. The core
  /// is already out of the group (it emitted `Removed` and stopped
  /// reconnecting), so `logout()` only wipes — no self-revoke matters here.
  Future<void> _setUpAgain() async {
    setState(() => _busy = true);
    try {
      await widget.core.logout();
      // On success the core moves to the unregistered state and the app shows
      // onboarding; this screen is gone, so there is nothing more to do.
    } catch (error) {
      if (mounted) {
        setState(() => _busy = false);
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(typedSnackBar(errorText(error)));
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Scaffold(
      appBar: shellAppBar(widget.core),
      body: Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            key: const Key('removed-screen'),
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(
                Icons.link_off,
                size: 48,
                color: theme.colorScheme.error,
              ),
              const SizedBox(height: 16),
              Text(
                'This device was removed',
                textAlign: TextAlign.center,
                style: theme.textTheme.titleMedium,
              ),
              const SizedBox(height: 12),
              const Text(
                'This device was removed from the group. It can no longer send '
                'or receive messages. Set it up again to link it back to your '
                'account, or leave it as it is to read your old messages.',
                textAlign: TextAlign.center,
              ),
              const SizedBox(height: 24),
              FilledButton(
                key: const Key('removed-set-up-again'),
                onPressed: _busy ? null : _setUpAgain,
                child: const Text('Set up again'),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
