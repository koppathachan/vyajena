// app-ui: Return setting in group info; device-pause: A paused device stays a
// member (change `quiet-devices-self-rejoin`). The info screen of the lobby, a
// named group and a channel: its members, those away marked, and whether paused
// devices return by themselves. A DM has none.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/arcade/motion.dart';
import '../app/errors.dart';
import '../app/names.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import '../members/member.dart';

/// The return setting's name.
const returnSettingLabel = 'Let paused devices return by themselves';

/// The mark of a member whose every device is paused.
const awayText = 'Away';

/// "Bob", "Bob and Carol", "Bob, Carol and Dan".
String joinNames(List<String> names) => names.length < 2
    ? names.join()
    : '${names.take(names.length - 1).join(', ')} and ${names.last}';

/// Opens the info screen of the chat [chatId], called [title].
Future<void> showGroupInfo(
  BuildContext context,
  CoreService core,
  int chatId, {
  required String title,
  bool channel = false,
}) => Navigator.of(context).push(
  MaterialPageRoute<void>(
    builder: (_) => GroupInfoScreen(
      core: core,
      chatId: chatId,
      title: title,
      channel: channel,
    ),
  ),
);

/// The lobby's, a named group's or a channel's info.
class GroupInfoScreen extends StatefulWidget {
  const GroupInfoScreen({
    super.key,
    required this.core,
    required this.chatId,
    required this.title,
    this.channel = false,
  });

  final CoreService core;

  /// 0 is the lobby.
  final int chatId;
  final String title;

  /// Whether this is a channel: the setting is one for all of them.
  final bool channel;

  @override
  State<GroupInfoScreen> createState() => _GroupInfoScreenState();
}

class _GroupInfoScreenState extends State<GroupInfoScreen> {
  late final UserNames _names = UserNames(widget.core);
  List<UserRef>? _members;
  Set<String> _away = const {};
  ReturnSettingView? _setting;
  bool _saving = false;
  StreamSubscription<CoreEvent>? _subscription;

  static String _key(UserRef user) => '${user.username}@${user.serverId}';

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_ChatsChanged ||
          event is CoreEvent_MembersChanged ||
          event is CoreEvent_Connection) {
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
      final core = widget.core;
      final (devices, away, setting) = await (
        widget.chatId == 0 || widget.channel
            ? core.members()
            : core.groupMembers(widget.chatId),
        core.awayMembers(widget.chatId),
        core.returnSetting(widget.chatId),
      ).wait;
      final members = [for (final m in byUser(devices)) m.user];
      await _names.load([...members, ...?setting?.needsUpdate]);
      if (!mounted) return;
      setState(() {
        _members = members;
        _away = {for (final user in away) _key(user)};
        _setting = setting;
      });
    } catch (error) {
      if (mounted) _tell(errorText(error));
    }
  }

  void _tell(String text) => ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(typedSnackBar(text));

  Future<void> _set(bool on) async {
    setState(() => _saving = true);
    try {
      await widget.core.setAutoReturn(widget.chatId, on);
    } catch (error) {
      if (mounted) {
        _tell(switch (error) {
          CoreError(kind: CoreErrorKind.offline) =>
            'This needs a connection. Nothing was changed.',
          CoreError(kind: CoreErrorKind.memberAppTooOld) =>
            'Not available yet: a member needs to update the app first.',
          _ => errorText(error),
        });
      }
    } finally {
      await _load();
      if (mounted) setState(() => _saving = false);
    }
  }

  Widget _returnSetting(ReturnSettingView setting) {
    final behind = [for (final u in setting.needsUpdate) _names.short(u)];
    final available = behind.isEmpty;
    final about = !available
        ? 'Not available yet. ${joinNames(behind)} '
              '${behind.length == 1 ? 'needs' : 'need'} to update the app '
              'first.'
        : setting.autoReturn
        ? 'A device that was away for a long time comes back without asking '
              'anyone.'
        : 'An admin has to agree before a device that was away for a long time '
              'is back.';
    final subtitle = Text(
      widget.channel ? '$about This is one setting for all channels.' : about,
      style: available ? null : asTyped(context),
    );
    if (!setting.isAdmin) {
      return ListTile(
        key: const Key('return-setting-text'),
        contentPadding: EdgeInsets.zero,
        title: Text(
          available
              ? '$returnSettingLabel: ${setting.autoReturn ? 'On' : 'Off'}'
              : returnSettingLabel,
        ),
        subtitle: subtitle,
      );
    }
    if (!available) {
      // Only the switch is faded: the reason stays easy to read.
      return MergeSemantics(
        child: ListTile(
          key: const Key('return-setting'),
          contentPadding: EdgeInsets.zero,
          title: const Text(returnSettingLabel),
          subtitle: subtitle,
          trailing: Opacity(
            opacity: 0.4,
            child: Switch(value: setting.autoReturn, onChanged: null),
          ),
        ),
      );
    }
    return SwitchListTile(
      key: const Key('return-setting'),
      contentPadding: EdgeInsets.zero,
      title: const Text(returnSettingLabel),
      subtitle: subtitle,
      value: setting.autoReturn,
      onChanged: _saving ? null : _set,
    );
  }

  @override
  Widget build(BuildContext context) {
    final members = _members;
    final text = Theme.of(context).textTheme;
    return Scaffold(
      appBar: pageBar(
        title: Text(widget.channel ? 'Channel info' : 'Group info'),
      ),
      body: members == null
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              key: const Key('group-info-list'),
              padding: const EdgeInsets.all(16),
              children: arcadeEntrances([
                Text(widget.title, style: asTyped(context, text.titleLarge)),
                const SizedBox(height: 16),
                if (_setting case final setting?) ...[
                  _returnSetting(setting),
                  const SizedBox(height: 16),
                ],
                Text(
                  members.length == 1
                      ? '1 member'
                      : '${members.length} members',
                  style: text.titleSmall,
                ),
                for (final user in members)
                  ListTile(
                    key: ValueKey('info-member-${user.username}'),
                    contentPadding: EdgeInsets.zero,
                    leading: const Icon(Icons.person_outline),
                    title: Text(_names.of(user), style: asTyped(context)),
                    subtitle: _away.contains(_key(user))
                        ? const Text(awayText)
                        : null,
                  ),
              ]),
            ),
    );
  }
}
