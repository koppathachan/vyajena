// app-ui: Update nudge. The blocking "please update" screen shown below the
// minimum version (change `update-nudge`). It is shown INSTEAD of proceeding to
// connect, so the user sees "update me", not an opaque connection failure from
// the server refusing an unsupported protocol version. The only way forward is
// the app's own compiled-in store link (store_links.dart) — never a URL from
// the server — plus a courtesy retry that re-reads the advisory.
import 'dart:async';

import 'package:flutter/material.dart';

import '../core/core_service.dart';
import 'update_banner.dart' show StoreOpener;
import 'store_links.dart';

/// A full-screen blocking screen: this app is too old for this server.
class MustUpdateScreen extends StatefulWidget {
  const MustUpdateScreen({super.key, required this.core, this.opener});

  final CoreService core;

  /// How to open the store link; defaults to launching it externally. The URL
  /// is always [storeUrl], a client constant.
  final StoreOpener? opener;

  @override
  State<MustUpdateScreen> createState() => _MustUpdateScreenState();
}

class _MustUpdateScreenState extends State<MustUpdateScreen> {
  bool _busy = false;

  /// Re-reads the advisory; if this app is no longer below the minimum the core
  /// clears the blocking state and starts, and this screen is gone.
  Future<void> _retry() async {
    setState(() => _busy = true);
    try {
      await widget.core.recheckUpdate();
    } on Object {
      // Fail-open: a failed re-check leaves the current state; the user retries.
    }
    if (mounted) setState(() => _busy = false);
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Scaffold(
      body: Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            key: const Key('must-update-screen'),
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(Icons.system_update, size: 64, color: scheme.primary),
              const SizedBox(height: 24),
              Text(
                'Please update Vyajena',
                style: Theme.of(context).textTheme.headlineSmall,
                textAlign: TextAlign.center,
              ),
              const SizedBox(height: 12),
              const Text(
                'This version is too old to connect to the server. '
                'Update to the latest version to continue.',
                textAlign: TextAlign.center,
              ),
              const SizedBox(height: 24),
              FilledButton.icon(
                key: const Key('must-update-open-store'),
                icon: const Icon(Icons.open_in_new),
                label: const Text('Update'),
                onPressed: () => (widget.opener ?? launchStoreUrl)(storeUrl()),
              ),
              const SizedBox(height: 8),
              TextButton(
                key: const Key('must-update-retry'),
                onPressed: _busy ? null : _retry,
                child: _busy
                    ? const SizedBox(
                        width: 18,
                        height: 18,
                        child: CircularProgressIndicator(strokeWidth: 2),
                      )
                    : const Text('Retry'),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
