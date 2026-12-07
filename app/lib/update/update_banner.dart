// app-ui: Update nudge. The soft, dismissible "update available" banner shown
// below the latest version (change `update-nudge`). It is never modal: the chat
// stays fully usable behind it. Tapping Update opens the app's own compiled-in
// store link (store_links.dart) — never a URL from the server. Dismiss hides it
// for the session; the next launch / next `GetServerInfo` re-evaluates.
import 'package:flutter/material.dart';

import 'store_links.dart';

/// Opens [url] in an external app; returns whether it launched. Injectable so
/// widget tests can assert which URL the nudge opens without launching one.
typedef StoreOpener = Future<bool> Function(String url);

/// A one-line "update available" banner with Update and dismiss actions.
class UpdateBanner extends StatelessWidget {
  const UpdateBanner({super.key, required this.onDismiss, this.opener});

  /// Hides the banner for this session.
  final VoidCallback onDismiss;

  /// How to open the store link; defaults to launching it externally. The URL
  /// is always [storeUrl], a client constant.
  final StoreOpener? opener;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Material(
      color: scheme.secondaryContainer,
      child: SafeArea(
        bottom: false,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 8, 8),
          child: Row(
            key: const Key('update-banner'),
            children: [
              Icon(Icons.system_update, size: 20, color: scheme.onSecondaryContainer),
              const SizedBox(width: 12),
              Expanded(
                child: Text(
                  'A new version of Vyajena is available.',
                  style: TextStyle(color: scheme.onSecondaryContainer),
                ),
              ),
              TextButton(
                onPressed: () => (opener ?? launchStoreUrl)(storeUrl()),
                child: const Text('Update'),
              ),
              IconButton(
                key: const Key('update-banner-dismiss'),
                tooltip: 'Dismiss',
                icon: Icon(Icons.close, color: scheme.onSecondaryContainer),
                onPressed: onDismiss,
              ),
            ],
          ),
        ),
      ),
    );
  }
}
