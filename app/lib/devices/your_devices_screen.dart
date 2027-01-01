// app-ui: Your devices. Lists the caller's own devices, paused ones and those in
// no group included, by the name only the user's own devices know
// (read-state-sync: Device names stay between a user's own devices), with the day
// each was last seen. Any device other than the one in use can be revoked; the
// one in use is marked "This device", can be renamed, and never offers a Revoke
// action, so the user can never remove their last device. Offline the last list
// shows.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/arcade/motion.dart';
import '../app/errors.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../chat/time_text.dart';
import '../core/core_service.dart';

/// View your own devices and revoke any but the one in use.
class YourDevicesScreen extends StatefulWidget {
  const YourDevicesScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<YourDevicesScreen> createState() => _YourDevicesScreenState();
}

class _YourDevicesScreenState extends State<YourDevicesScreen> {
  List<OwnDeviceView> _devices = const [];
  bool _loading = true;
  StreamSubscription<CoreEvent>? _subscription;

  /// The hex id currently being revoked, so its row shows progress and no
  /// other revoke can start meanwhile.
  String? _revoking;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_DeviceNamesChanged) {
        _show(widget.core.ownDevices);
      } else if (event case CoreEvent_Connection(
        status: ConnectionStatus.connected,
      )) {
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

  Future<void> _show(Future<List<OwnDeviceView>> Function() read) async {
    final devices = await read();
    if (!mounted) return;
    setState(() {
      _devices = devices;
      _loading = false;
    });
  }

  /// The last list first, then the server's; without a connection the last one
  /// stays.
  Future<void> _load() async {
    try {
      await _show(widget.core.ownDevices);
      await _show(widget.core.refreshOwnDevices);
    } on CoreError catch (error) {
      if (error.kind == CoreErrorKind.offline ||
          error.kind == CoreErrorKind.network) {
        return;
      }
      _tell(errorText(error));
    }
  }

  void _tell(String text) {
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(typedSnackBar(text));
  }

  Future<void> _rename(OwnDeviceView device) async {
    final name = await showDialog<String>(
      context: context,
      builder: (_) => _RenameDialog(name: device.name ?? ''),
    );
    if (name == null || !mounted) return;
    try {
      await widget.core.renameDevice(device.device, name);
      await _show(widget.core.ownDevices);
    } catch (error) {
      _tell(errorText(error));
    }
  }

  Future<void> _revoke(OwnDeviceView device) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        scrollable: true,
        title: const Text('Revoke this device?'),
        content: Text(
          '“${_name(device)}” will be signed out and removed from your groups.'
          '${device.holdsIdentityKey ?? false ? _identityWarning : ''}',
          style: asTyped(context),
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
    setState(() => _revoking = device.device);
    try {
      await widget.core.revokeDevice(device.device);
      await _load();
    } catch (error) {
      _tell(errorText(error));
    } finally {
      if (mounted) setState(() => _revoking = null);
    }
  }

  static const _identityWarning =
      '\n\nIt is the device you signed up with. Without it you cannot link new '
      'devices.';

  /// A device's name, or its short id (the first 8 hex characters) while this
  /// device does not know the name.
  static String _name(OwnDeviceView device) =>
      device.name ??
      (device.device.length > 8
          ? device.device.substring(0, 8)
          : device.device);

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return Scaffold(
      appBar: pageBar(title: const Text('Your devices')),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              key: const Key('your-devices-list'),
              padding: const EdgeInsets.all(16),
              children: arcadeEntrances([
                Text(
                  'The devices signed in to your account. Revoke one you no '
                  'longer use or have lost; it is signed out and removed from '
                  'your groups. Only your own devices see their names.',
                  style: text.bodyMedium,
                ),
                const SizedBox(height: 16),
                for (final device in _devices)
                  _DeviceTile(
                    key: Key('device-${device.device}'),
                    device: device,
                    name: _name(device),
                    busy: _revoking == device.device,
                    onRename: () => _rename(device),
                    onRevoke: _revoking != null ? null : () => _revoke(device),
                  ),
              ]),
            ),
    );
  }
}

/// One device row: its name, the day it was last seen, "Paused" when it is, and
/// Revoke; the one in use is marked and offers Rename instead.
class _DeviceTile extends StatelessWidget {
  const _DeviceTile({
    super.key,
    required this.device,
    required this.name,
    required this.busy,
    required this.onRename,
    required this.onRevoke,
  });

  final OwnDeviceView device;
  final String name;
  final bool busy;
  final VoidCallback onRename;
  final VoidCallback? onRevoke;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final seen = seenDayText(device.lastSeenAtMs?.toInt());
    return ListTile(
      contentPadding: EdgeInsets.zero,
      leading: Icon(
        device.thisDevice ? Icons.smartphone : Icons.devices_outlined,
      ),
      title: Text(name, style: asTyped(context)),
      subtitle: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (device.thisDevice)
            const Text('This device')
          else if (seen != null)
            Text('Last seen $seen'),
          if (device.paused) const Text('Paused'),
        ],
      ),
      trailing: device.thisDevice
          ? TextButton(
              key: Key('rename-${device.device}'),
              onPressed: onRename,
              child: const Text('Rename'),
            )
          : busy
          ? const SizedBox(
              width: 20,
              height: 20,
              child: CircularProgressIndicator(strokeWidth: 2),
            )
          : TextButton(
              key: Key('revoke-${device.device}'),
              onPressed: onRevoke,
              child: Text('Revoke', style: TextStyle(color: scheme.error)),
            ),
    );
  }
}

/// Asks for the device's new name; pops it trimmed, or null.
class _RenameDialog extends StatefulWidget {
  const _RenameDialog({required this.name});

  final String name;

  @override
  State<_RenameDialog> createState() => _RenameDialogState();
}

class _RenameDialogState extends State<_RenameDialog> {
  late final _controller = TextEditingController(text: widget.name);

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    scrollable: true,
    title: const Text('Rename this device'),
    content: TextField(
      key: const Key('rename-device-field'),
      controller: _controller,
      autofocus: true,
      decoration: const InputDecoration(labelText: 'Device name'),
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.of(context).pop(),
        child: const Text('Cancel'),
      ),
      ListenableBuilder(
        listenable: _controller,
        builder: (context, _) {
          final name = _controller.text.trim();
          return FilledButton(
            key: const Key('rename-device-save'),
            onPressed: name.isEmpty
                ? null
                : () => Navigator.of(context).pop(name),
            child: const Text('Save'),
          );
        },
      ),
    ],
  );
}
