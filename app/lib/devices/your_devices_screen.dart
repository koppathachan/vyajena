// app-ui: Your devices. Lists the caller's own devices (hex ids) and lets
// them revoke any device other than the one in use; the device in use is
// marked "This device" and never offers a Revoke action, so the user can
// never remove their last device.
import 'package:flutter/material.dart';

import '../app/arcade/motion.dart';
import '../app/errors.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// View your own devices and revoke any but the one in use.
class YourDevicesScreen extends StatefulWidget {
  const YourDevicesScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<YourDevicesScreen> createState() => _YourDevicesScreenState();
}

class _YourDevicesScreenState extends State<YourDevicesScreen> {
  /// This user's own device hex ids, as `core.members()` lists them.
  List<String> _devices = [];

  /// The hex id of the device in use (`core.deviceId()`); never revocable.
  String? _current;

  bool _loading = true;

  /// The hex id currently being revoked, so its row shows progress and no
  /// other revoke can start meanwhile.
  String? _revoking;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final user = widget.core.user.value;
      final id = await widget.core.deviceId();
      final members = await widget.core.members();
      final mine = [
        for (final m in members)
          if (user != null &&
              m.user.username == user.username &&
              m.user.serverId == user.serverId)
            m.device,
      ];
      if (!mounted) return;
      setState(() {
        _current = id;
        _devices = mine;
        _loading = false;
      });
    } catch (error) {
      if (!mounted) return;
      setState(() => _loading = false);
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  Future<void> _revoke(String device) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Revoke this device?'),
        content: const Text(
          'It will be signed out and removed from your group.',
        ),
        actions: [
          TextButton(
            key: const Key('revoke-cancel'),
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            key: const Key('revoke-confirm'),
            style: FilledButton.styleFrom(
              backgroundColor: Theme.of(context).colorScheme.error,
            ),
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Revoke'),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    setState(() => _revoking = device);
    try {
      await widget.core.revokeDevice(device);
      await _load();
    } catch (error) {
      if (!mounted) return;
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(typedSnackBar(errorText(error)));
    } finally {
      if (mounted) setState(() => _revoking = null);
    }
  }

  /// A device's short, readable id: the first 8 hex characters.
  static String _short(String hex) => hex.length > 8 ? hex.substring(0, 8) : hex;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return Scaffold(
      appBar: AppBar(title: const Text('Your devices')),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              key: const Key('your-devices-list'),
              padding: const EdgeInsets.all(16),
              children: arcadeEntrances([
                Text(
                  'The devices signed in to your account. Revoke one you no '
                  'longer use or have lost; it is signed out and removed from '
                  'your group.',
                  style: text.bodyMedium,
                ),
                const SizedBox(height: 16),
                for (final device in _devices)
                  _DeviceTile(
                    key: Key('device-$device'),
                    hex: _short(device),
                    isCurrent: device == _current,
                    busy: _revoking == device,
                    // The device in use is never revocable, so the user can
                    // never remove their last device from the app.
                    onRevoke: device == _current || _revoking != null
                        ? null
                        : () => _revoke(device),
                    revokeKey: Key('revoke-$device'),
                  ),
              ]),
            ),
    );
  }
}

/// One device row: its short hex id, a "This device" marker for the one in
/// use, and a Revoke action for any other.
class _DeviceTile extends StatelessWidget {
  const _DeviceTile({
    super.key,
    required this.hex,
    required this.isCurrent,
    required this.busy,
    required this.onRevoke,
    required this.revokeKey,
  });

  final String hex;
  final bool isCurrent;
  final bool busy;
  final VoidCallback? onRevoke;
  final Key revokeKey;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return ListTile(
      contentPadding: EdgeInsets.zero,
      leading: Icon(
        isCurrent ? Icons.smartphone : Icons.devices_outlined,
      ),
      title: Text(hex, style: asTyped(context)),
      subtitle: isCurrent ? const Text('This device') : null,
      trailing: isCurrent
          ? null
          : busy
          ? const SizedBox(
              width: 20,
              height: 20,
              child: CircularProgressIndicator(strokeWidth: 2),
            )
          : TextButton(
              key: revokeKey,
              onPressed: onRevoke,
              child: Text('Revoke', style: TextStyle(color: scheme.error)),
            ),
    );
  }
}
