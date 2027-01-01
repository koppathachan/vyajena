// device-pause: Quiet devices list; Nudge a quiet device; Evict a device
// (change `quiet-devices-self-rejoin`). For a server admin: the devices that have
// not connected for a long time, by user, with how many of the user's devices
// they are. A device has no name here, because the admin's app never learns one.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/arcade/motion.dart';
import '../app/errors.dart';
import '../app/names.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../chat/time_text.dart';
import '../core/core_service.dart';

/// "Bob: 1 of 3 devices quiet, last seen 2 December".
String quietUserText(String name, QuietUserView user) {
  final seen = [for (final d in user.devices) ?d.lastSeenAtMs?.toInt()];
  final last = seenDayText(
    seen.isEmpty ? null : seen.reduce((a, b) => a > b ? a : b),
  );
  final devices = user.deviceCount == 1 ? 'device' : 'devices';
  return '$name: ${user.quietCount} of ${user.deviceCount} $devices quiet, '
      '${last == null ? 'never seen' : 'last seen $last'}';
}

/// What the admin is told once a nudge was answered.
String nudgeText(NudgeResult result, String name) => switch (result) {
  NudgeResult.sent => "Sent. $name's device is asked to open the app.",
  NudgeResult.noPushToken =>
    "$name's device can't be reached: it takes no notifications.",
  NudgeResult.limitReached =>
    'This device was already nudged in the last 24 hours.',
};

/// What the admin confirms before a device of [name] is evicted: [keeps] is how
/// many devices the user has left.
String evictText(
  String name, {
  required int? lastSeenAtMs,
  required int keeps,
}) {
  final last = seenDayText(lastSeenAtMs);
  final kept = switch (keeps) {
    0 => '$name has no other device.',
    1 => '$name keeps 1 device.',
    _ => '$name keeps $keeps devices.',
  };
  return '${last == null ? 'It was never seen' : 'It was last seen $last'}. '
      '$kept\n\n'
      'The device is signed out and leaves every group for good. If it is the '
      'device $name signed up with, $name needs a new invite.';
}

/// Opens the quiet devices.
Future<void> showQuietDevices(BuildContext context, CoreService core) =>
    Navigator.of(context).push(
      MaterialPageRoute<void>(builder: (_) => QuietDevicesScreen(core: core)),
    );

/// The quiet devices of every user, with Nudge, Evict and Dismiss for each.
class QuietDevicesScreen extends StatefulWidget {
  const QuietDevicesScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<QuietDevicesScreen> createState() => _QuietDevicesScreenState();
}

class _QuietDevicesScreenState extends State<QuietDevicesScreen> {
  late final UserNames _names = UserNames(widget.core);
  List<QuietUserView>? _users;
  UserRef? _owner;
  StreamSubscription<CoreEvent>? _subscription;

  /// The device a nudge or an evict runs for.
  String? _busy;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_QuietDevicesChanged) _load();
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
      final users = await widget.core.quietDevices();
      final owner = await widget.core.adminUser();
      await _names.load([for (final u in users) u.user]);
      if (!mounted) return;
      setState(() {
        _users = users;
        _owner = owner;
      });
      // What is on screen needs no notification any more.
      await widget.core.quietDevicesAnnounced();
    } catch (error) {
      _tell(errorText(error));
    }
  }

  void _tell(String text) {
    if (!mounted) return;
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(typedSnackBar(text));
  }

  Future<void> _run(String device, Future<void> Function() action) async {
    setState(() => _busy = device);
    try {
      await action();
    } catch (error) {
      _tell(errorText(error));
    } finally {
      if (mounted) setState(() => _busy = null);
    }
  }

  Future<void> _dismiss(QuietDeviceView device) async {
    try {
      await widget.core.dismissQuietDevice(device.device);
    } catch (error) {
      _tell(errorText(error));
    }
    await _load();
  }

  Future<void> _nudge(QuietUserView user, QuietDeviceView device) =>
      _run(device.device, () async {
        final result = await widget.core.nudgeDevice(user.user, device.device);
        _tell(nudgeText(result, _names.short(user.user)));
      });

  Future<void> _evict(QuietUserView user, QuietDeviceView device) async {
    final name = _names.short(user.user);
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialog) => AlertDialog(
        key: const Key('evict-dialog'),
        scrollable: true,
        title: Text('Evict a device of $name?', style: asTyped(dialog)),
        content: Text(
          evictText(
            name,
            lastSeenAtMs: device.lastSeenAtMs?.toInt(),
            keeps: user.deviceCount - 1,
          ),
          style: asTyped(dialog),
        ),
        actions: [
          TextButton(
            key: const Key('evict-cancel'),
            onPressed: () => Navigator.of(dialog).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            key: const Key('evict-confirm'),
            style: FilledButton.styleFrom(
              backgroundColor: Theme.of(dialog).colorScheme.error,
              foregroundColor: Theme.of(dialog).colorScheme.onError,
            ),
            onPressed: () => Navigator.of(dialog).pop(true),
            child: const Text('Evict'),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    await _run(device.device, () async {
      await widget.core.evictDevice(user.user, device.device);
      await _load();
    });
  }

  bool _isOwner(UserRef user) =>
      _owner?.username == user.username && _owner?.serverId == user.serverId;

  Widget _device(QuietUserView user, QuietDeviceView device) {
    final text = Theme.of(context).textTheme;
    final busy = _busy != null;
    final last = seenDayText(device.lastSeenAtMs?.toInt());
    return Column(
      key: Key('quiet-${device.device}'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (user.devices.length > 1) ...[
          const SizedBox(height: 12),
          Text(
            last == null ? 'Never seen' : 'Last seen $last',
            style: text.bodyMedium,
          ),
        ],
        if (device.holdsGroupsBack) ...[
          const SizedBox(height: 8),
          Text(
            'Its app is too old, which holds its groups back.',
            style: text.bodyMedium,
          ),
        ],
        const SizedBox(height: 8),
        OverflowBar(
          alignment: MainAxisAlignment.end,
          overflowAlignment: OverflowBarAlignment.end,
          spacing: 8,
          overflowSpacing: 8,
          children: [
            TextButton(
              key: Key('quiet-dismiss-${device.device}'),
              onPressed: busy ? null : () => _dismiss(device),
              child: const Text('Dismiss'),
            ),
            if (!_isOwner(user.user))
              TextButton(
                key: Key('quiet-evict-${device.device}'),
                onPressed: busy ? null : () => _evict(user, device),
                child: Text(
                  'Evict',
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
            FilledButton(
              key: Key('quiet-nudge-${device.device}'),
              onPressed: busy ? null : () => _nudge(user, device),
              child: const Text('Nudge'),
            ),
          ],
        ),
      ],
    );
  }

  Widget _user(QuietUserView user) => Padding(
    padding: const EdgeInsets.only(bottom: 12),
    child: Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              quietUserText(_names.short(user.user), user),
              style: asTyped(context, Theme.of(context).textTheme.titleSmall),
            ),
            for (final device in user.devices) _device(user, device),
          ],
        ),
      ),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final users = _users;
    return Scaffold(
      appBar: pageBar(title: const Text('Quiet devices')),
      body: users == null
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              key: const Key('quiet-devices-list'),
              padding: const EdgeInsets.all(16),
              children: arcadeEntrances([
                Text(
                  users.isEmpty
                      ? 'No device is quiet.'
                      : 'These devices have not connected for a long time. '
                            'They come back by themselves when they are used '
                            'again. Dismiss hides one until it is quiet anew.',
                ),
                const SizedBox(height: 16),
                for (final user in users) _user(user),
              ]),
            ),
    );
  }
}
