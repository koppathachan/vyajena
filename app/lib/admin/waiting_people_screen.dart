// invite-proof: People without a valid proof wait for the admin. Who waits, why,
// and the two things an admin can do: compare safety numbers, or refuse.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/arcade/balls.dart';
import '../app/errors.dart';
import '../app/page_bar.dart';
import '../app/shell_app_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import '../members/safety_number.dart';
import 'admin_ball.dart';

/// Why somebody waits.
String waitingReasonText(WaitingReasonView reason) => switch (reason) {
  WaitingReasonView.noProof =>
    'Nothing proves their invite. Their app may be old, or nobody invited them.',
  WaitingReasonView.falseProof => 'The proof of their invite is not valid.',
  WaitingReasonView.expired => 'Their invite has expired.',
  WaitingReasonView.revoked => 'You revoked their invite.',
  WaitingReasonView.usedByAnother =>
    'Their invite already let somebody else in.',
};

/// "1 person is waiting".
String waitingCountText(int count) =>
    count == 1 ? '1 person is waiting' : '$count people are waiting';

/// The people who wait.
class WaitingPeopleScreen extends StatefulWidget {
  const WaitingPeopleScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<WaitingPeopleScreen> createState() => _WaitingPeopleScreenState();
}

class _WaitingPeopleScreenState extends State<WaitingPeopleScreen> {
  List<WaitingPersonView>? _people;
  String? _error;
  bool _busy = false;
  StreamSubscription<CoreEvent>? _subscription;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_WaitingPeopleChanged) _load();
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
      final people = await widget.core.waitingPeople();
      if (mounted) setState(() => _people = people);
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    }
  }

  Future<void> _compare(UserRef user) async {
    final messenger = ScaffoldMessenger.of(context);
    final same = await compareSafetyNumber(
      context,
      widget.core,
      user,
      userText(user),
    );
    if (same) {
      messenger.showSnackBar(typedSnackBar('${userText(user)} is in.'));
    }
    await _load();
  }

  Future<void> _refuse(UserRef user) async {
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        scrollable: true,
        title: Text('Refuse ${userText(user)}?', style: asTyped(context)),
        content: const Text(
          'Their account is removed from the server. To let them in later, '
          'invite them again.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            key: const Key('refuse-confirm'),
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Refuse'),
          ),
        ],
      ),
    );
    if (sure != true || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.core.refuseWaiting(user);
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
    await _load();
  }

  @override
  Widget build(BuildContext context) {
    final people = _people;
    return Scaffold(
      appBar: pageBar(title: const Text('Waiting for you')),
      body: ListView(
        children: [
          const Padding(
            padding: EdgeInsets.all(16),
            child: Text(
              'These people registered, but nothing proves that you invited '
              'them. They see nothing until you let them in.',
            ),
          ),
          if (_error case final error?)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16),
              child: Text(
                error,
                style: asTyped(
                  context,
                  TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
            ),
          if (people != null && people.isEmpty)
            const Padding(
              padding: EdgeInsets.all(16),
              child: Center(child: Text('Nobody is waiting')),
            ),
          for (final (i, person) in (people ?? const []).indexed)
            BallRow(
              index: i,
              child: Column(
                children: [
                  ListTile(
                    key: ValueKey('waiting-${person.user.username}'),
                    leading: AdminBall(
                      Icons.person_outline,
                      id: userText(person.user),
                    ),
                    title: Text(userText(person.user), style: asTyped(context)),
                    subtitle: Text(waitingReasonText(person.reason)),
                  ),
                  OverflowBar(
                    alignment: MainAxisAlignment.end,
                    spacing: 8,
                    children: [
                      TextButton(
                        key: ValueKey('refuse-${person.user.username}'),
                        onPressed: _busy ? null : () => _refuse(person.user),
                        child: const Text('Refuse'),
                      ),
                      FilledButton.tonal(
                        key: ValueKey('compare-${person.user.username}'),
                        onPressed: _busy ? null : () => _compare(person.user),
                        child: const Text('Compare numbers'),
                      ),
                      const SizedBox(width: 8),
                    ],
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}
