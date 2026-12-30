// invite-proof: The lobby names who may invite. The owner confirms once whose
// invites let somebody in while the owner's phone is off.
import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/names.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

const invitersOffText =
    'New people wait until an admin\'s phone is online. Turn this on and '
    'any member\'s phone lets in the people you and your server admins '
    'invited.';

const invitersOnText =
    'Any member\'s phone lets in the people these admins invited:';

/// Whose app is in the way.
String oldAppsText(Iterable<String> names) =>
    'These people must update their app first: ${names.join(', ')}.';

/// Whether any member's phone lets in invited people, and turning it on.
class InvitersCard extends StatefulWidget {
  const InvitersCard({
    super.key,
    required this.core,
    required this.names,
    required this.admins,
  });

  final CoreService core;
  final UserNames names;

  /// The owner and the server admins: who may invite once this is on.
  final List<UserRef> admins;

  @override
  State<InvitersCard> createState() => _InvitersCardState();
}

class _InvitersCardState extends State<InvitersCard> {
  List<UserRef>? _inviters;
  List<UserRef> _oldApps = const [];
  bool _loaded = false;
  bool _busy = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(InvitersCard old) {
    super.didUpdateWidget(old);
    if (old.admins != widget.admins) _load();
  }

  Future<void> _load() async {
    try {
      final inviters = await widget.core.inviters();
      final oldApps = inviters == null
          ? await widget.core.peopleWithOldApps()
          : const <UserRef>[];
      await widget.names.load([...?inviters, ...oldApps]);
      if (mounted) {
        setState(() {
          _inviters = inviters;
          _oldApps = oldApps;
          _loaded = true;
        });
      }
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    }
  }

  Future<void> _confirm() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.core.setInviters(widget.admins);
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
    await _load();
  }

  @override
  Widget build(BuildContext context) {
    if (!_loaded && _error == null) return const SizedBox.shrink();
    final theme = Theme.of(context);
    final inviters = _inviters;
    return Card.outlined(
      key: const Key('inviters-card'),
      margin: const EdgeInsets.all(16),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Letting people in', style: theme.textTheme.titleSmall),
            const SizedBox(height: 8),
            Text(inviters == null ? invitersOffText : invitersOnText),
            if (inviters != null) ...[
              const SizedBox(height: 4),
              Text(
                inviters.map(widget.names.of).join(', '),
                key: const Key('inviters-names'),
                style: asTyped(context, theme.textTheme.bodyMedium),
              ),
            ],
            if (_oldApps.isNotEmpty) ...[
              const SizedBox(height: 8),
              Text(
                oldAppsText(_oldApps.map(widget.names.of)),
                key: const Key('inviters-old-apps'),
                style: asTyped(
                  context,
                  TextStyle(color: theme.colorScheme.error),
                ),
              ),
            ],
            if (_error case final error?) ...[
              const SizedBox(height: 8),
              Text(
                error,
                style: asTyped(
                  context,
                  TextStyle(color: theme.colorScheme.error),
                ),
              ),
            ],
            if (_loaded && inviters == null)
              Align(
                alignment: Alignment.centerRight,
                child: FilledButton(
                  key: const Key('inviters-confirm'),
                  onPressed: _busy || _oldApps.isNotEmpty ? null : _confirm,
                  child: const Text('Turn on'),
                ),
              ),
          ],
        ),
      ),
    );
  }
}
