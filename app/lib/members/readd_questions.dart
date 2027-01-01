// group-membership: Approved devices return without a person (change
// `quiet-devices-self-rejoin`). The devices that need this user's agreement to
// be back in a chat: a row at the top of the Chats list, shown only while there
// is one, and the screen it opens. Never a dialog over the screen in use.
// Agreeing and "Not now" both work offline; the core adds an agreed device once
// it is connected.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/arcade/motion.dart';
import '../app/errors.dart';
import '../app/names.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../chat/chat_model.dart' show lobbyName, unnamedGroupName;
import '../core/core_service.dart';

/// The row on the Chats list for [waiting] devices still without an answer and
/// [agreed] ones not added yet.
String readdEntryText({required int waiting, required int agreed}) =>
    switch ((waiting, agreed)) {
      (0, 1) => '1 device will be added once you are connected',
      (0, _) => '$agreed devices will be added once you are connected',
      (1, _) => '1 device is asking to come back',
      _ => '$waiting devices are asking to come back',
    };

/// The questions still open, re-read whenever the core says they changed.
abstract class _QuestionsState<T extends StatefulWidget> extends State<T> {
  CoreService get core;

  List<ReaddQuestionView>? questions;
  StreamSubscription<CoreEvent>? _subscription;

  @override
  void initState() {
    super.initState();
    _subscription = core.events.listen((event) {
      if (event is CoreEvent_ReaddPrompt ||
          event is CoreEvent_ReaddQuestionsChanged) {
        load();
      }
    });
    load();
  }

  @override
  void dispose() {
    _subscription?.cancel();
    super.dispose();
  }

  /// Reads what the rows need beside the questions themselves.
  Future<void> prepare(List<ReaddQuestionView> found) async {}

  Future<void> load() async {
    try {
      final found = await core.readdQuestions();
      await prepare(found);
      if (mounted) setState(() => questions = found);
    } on Object {
      // Kept as it was; the next change reads it again.
    }
  }
}

/// The row at the top of the Chats list; nothing while no device asks.
class ReaddQuestionsEntry extends StatefulWidget {
  const ReaddQuestionsEntry({super.key, required this.core});

  final CoreService core;

  @override
  State<ReaddQuestionsEntry> createState() => _ReaddQuestionsEntryState();
}

class _ReaddQuestionsEntryState extends _QuestionsState<ReaddQuestionsEntry> {
  @override
  CoreService get core => widget.core;

  @override
  Widget build(BuildContext context) {
    final all = questions ?? const <ReaddQuestionView>[];
    if (all.isEmpty) return const SizedBox.shrink();
    final agreed = all.where((q) => q.agreed).length;
    return ListTile(
      key: const Key('readd-questions-entry'),
      leading: const Icon(Icons.phonelink_ring_outlined),
      title: Text(readdEntryText(waiting: all.length - agreed, agreed: agreed)),
      trailing: const Icon(Icons.chevron_right),
      onTap: () => showReaddQuestions(context, core),
    );
  }
}

/// Opens the questions.
Future<void> showReaddQuestions(BuildContext context, CoreService core) =>
    Navigator.of(context).push(
      MaterialPageRoute<void>(builder: (_) => ReaddQuestionsScreen(core: core)),
    );

/// Every device that asks to be back, each with its two answers.
class ReaddQuestionsScreen extends StatefulWidget {
  const ReaddQuestionsScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<ReaddQuestionsScreen> createState() => _ReaddQuestionsScreenState();
}

class _ReaddQuestionsScreenState extends _QuestionsState<ReaddQuestionsScreen> {
  late final UserNames _names = UserNames(widget.core);
  Map<int, ChatKindInfo> _chats = const {};
  Map<String, String> _ownNames = const {};

  @override
  CoreService get core => widget.core;

  @override
  Future<void> prepare(List<ReaddQuestionView> found) async {
    _chats = {for (final c in await core.chats()) c.chatId: c.kind};
    _ownNames = {for (final d in await core.deviceNames()) d.device: d.name};
    await _names.load([
      for (final q in found) q.user,
      for (final kind in _chats.values)
        if (kind case ChatKindInfo_Dm(:final peer)) peer,
    ]);
  }

  bool _isMe(UserRef user) {
    final me = core.user.value;
    return me != null &&
        me.username == user.username &&
        me.serverId == user.serverId;
  }

  String _question(ReaddQuestionView q) {
    final kind = _chats[q.chatId];
    final where = switch (kind) {
      ChatKindInfo_Lobby() => lobbyName,
      ChatKindInfo_Group(:final name) => name ?? unnamedGroupName,
      ChatKindInfo_Channel() => 'the channels',
      ChatKindInfo_Dm(:final peer) =>
        _isMe(q.user) ? 'your chat with ${_names.short(peer)}' : 'your chat',
      null => q.chatId == 0 ? lobbyName : 'a group',
    };
    final who = !_isMe(q.user)
        ? "${_names.short(q.user)}'s device"
        : switch (_ownNames[q.device]) {
            final String name => 'Your device “$name”',
            null => 'A device of yours',
          };
    return '$who wants to come back to $where';
  }

  Future<void> _answer(Future<void> Function() answer) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await answer();
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
    await load();
  }

  Widget _card(ReaddQuestionView q) {
    final text = Theme.of(context).textTheme;
    final id = '${q.chatId}-${q.device}';
    return Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: Card(
        key: Key('readd-$id'),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(_question(q), style: asTyped(context, text.titleSmall)),
              const SizedBox(height: 8),
              Text(
                q.agreed
                    ? 'You agreed. It is added once you are connected.'
                    : _isMe(q.user)
                    ? 'Agree only if you still have this device.'
                    : 'Agree only if you know this is really them.',
                style: text.bodyMedium,
              ),
              const SizedBox(height: 12),
              OverflowBar(
                alignment: MainAxisAlignment.end,
                overflowAlignment: OverflowBarAlignment.end,
                spacing: 8,
                overflowSpacing: 8,
                children: [
                  TextButton(
                    key: Key('readd-dismiss-$id'),
                    onPressed: () =>
                        _answer(() => core.dismissReadd(q.chatId, q.device)),
                    child: Text(q.agreed ? 'Take back' : 'Not now'),
                  ),
                  if (!q.agreed)
                    FilledButton(
                      key: Key('readd-agree-$id'),
                      onPressed: () =>
                          _answer(() => core.confirmReadd(q.chatId, q.device)),
                      child: const Text('Agree'),
                    ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final all = questions;
    return Scaffold(
      appBar: pageBar(title: const Text('Coming back')),
      body: all == null
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              key: const Key('readd-questions-list'),
              padding: const EdgeInsets.all(16),
              children: arcadeEntrances([
                Text(
                  all.isEmpty
                      ? 'No device is asking to come back.'
                      : 'These devices were away and need a person to agree '
                            'before they are back in a chat. “Not now” puts a '
                            'question away for 7 days.',
                ),
                const SizedBox(height: 16),
                for (final q in all) _card(q),
              ]),
            ),
    );
  }
}
