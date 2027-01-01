// app-shell: Member profile (change `shell-nav-consistency`). Tapping another
// member on the Contacts tab opens this: their avatar, name and device count, a
// Message button that opens or starts the DM (or says DMs are not offered yet), and
// the report/block affordances (change `report-and-block`). It replaces the
// per-member row actions of the retired members list.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/moderation.dart';
import '../app/names.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../app/routes.dart';
import '../chat/dm_screen.dart';
import '../chat/share_mention.dart';
import '../core/core_service.dart';
import '../pet/member_pet_indicator.dart';
import '../shell/avatars.dart';
import '../shell/desktop_pane.dart';
import 'contacts_tab.dart' show dmsUnavailableText;
import 'member.dart';
import 'safety_number.dart';
import 'verified_badge.dart';

/// Opens [member]'s profile: in the desktop shell's detail pane, else as a
/// screen.
Future<void> openMemberProfile(
  BuildContext context,
  CoreService core,
  MemberUser member,
) async {
  final pane = DesktopPane.maybeOf(context);
  if (pane != null) return pane.openMember(member);
  await Navigator.of(context).push(
    MaterialPageRoute<void>(
      builder: (_) => MemberProfileScreen(core: core, member: member),
    ),
  );
}

/// Opens the profile of [user], shown as [name], from a tapped mention: this
/// user's own, another member's, or a notice that they left (app-ui: Names in
/// messages open what they name).
Future<void> openUser(
  BuildContext context,
  CoreService core,
  UserRef user,
  String name,
) async {
  if (user == core.user.value) {
    await Navigator.of(context).pushNamed(Routes.profile);
    return;
  }
  final messenger = ScaffoldMessenger.of(context);
  final MemberUser? member;
  try {
    member = byUser(await core.members())
        .where((m) => m.user == user)
        .firstOrNull;
  } catch (error) {
    messenger.showSnackBar(typedSnackBar(errorText(error)));
    return;
  }
  if (member == null) {
    messenger.showSnackBar(typedSnackBar('$name is no longer a member'));
    return;
  }
  if (context.mounted) await openMemberProfile(context, core, member);
}

/// The profile of another member, reached by tapping them on the Contacts tab.
class MemberProfileScreen extends StatefulWidget {
  const MemberProfileScreen({
    super.key,
    required this.core,
    required this.member,
  });

  final CoreService core;

  /// The member and their devices in the group.
  final MemberUser member;

  @override
  State<MemberProfileScreen> createState() => _MemberProfileScreenState();
}

class _MemberProfileScreenState extends State<MemberProfileScreen> {
  late final UserNames _names = UserNames(widget.core);
  UserRef get _user => widget.member.user;

  static String _key(UserRef user) => '${user.username}@${user.serverId}';

  bool _loaded = false;

  /// Whether the server knows DMs: only then "Message" opens one, else it says
  /// so (app-ui: Contact tap).
  bool _dms = false;

  /// Whether this user is blocked on this device (moderation: Block a user).
  bool _blocked = false;

  /// This member's verified-identity badge (invite-verified-identity).
  VerifiedStatus _verified = VerifiedStatus.unverified;
  StreamSubscription<CoreEvent>? _subscription;

  /// Whether this member's changed safety number awaits re-trust.
  bool _retrust = false;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event case CoreEvent_IdentityKeyChanged(:final user)) {
        if (_key(user) == _key(_user)) _load();
      }
      if (event case CoreEvent_ProfileChanged(:final user)) {
        if (_key(user) == _key(_user)) {
          _names.forget(user);
          _load();
        }
      }
    });
    // DM availability is learnt when the device connects, which may be after this
    // screen opened: look again on every change.
    widget.core.connection.addListener(_load);
    _load();
  }

  @override
  void dispose() {
    widget.core.connection.removeListener(_load);
    _subscription?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      await _names.load([_user]);
      final dms = await widget.core.dmsAvailable();
      final blocked = {
        for (final u in await widget.core.blockedUsers()) _key(u),
      }.contains(_key(_user));
      // invite-verified-identity: learn this member's attestation (if any) and
      // re-derive the badge against the pinned keys. Best-effort: a failure
      // here never blocks the rest of the profile.
      var verified = VerifiedStatus.unverified;
      try {
        await widget.core.refreshAttestations([_user]);
        verified = await widget.core.verifiedState(_user);
      } catch (_) {
        // Offline or no record: leave the badge off.
      }
      var retrust = false;
      try {
        retrust = (await widget.core.identityRetrustPending()).any(
          (u) => _key(u) == _key(_user),
        );
      } catch (_) {
        // Best-effort, like the badge.
      }
      if (mounted) {
        setState(() {
          _retrust = retrust;
          _dms = dms;
          _blocked = blocked;
          _verified = verified;
          _loaded = true;
        });
      }
    } catch (error) {
      if (mounted) {
        setState(() => _loaded = true);
        _tell(errorText(error));
      }
    }
  }

  void _tell(String text) => ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(typedSnackBar(text));

  /// Opens or starts the DM with this member (app-ui: Contact tap): DM
  /// availability is asked afresh, and when DMs are not offered a snack bar says
  /// why nothing opens, so the button never does nothing.
  Future<void> _message() async {
    final dms = await widget.core.dmsAvailable();
    if (!mounted) return;
    if (dms != _dms) setState(() => _dms = dms);
    if (dms) {
      await messageUser(context, widget.core, _user);
    } else {
      _tell(dmsUnavailableText);
    }
  }

  /// Reports this member to the admin after asking for a reason (moderation:
  /// Report a user; app-ui: Report a message or a user).
  Future<void> _report() async {
    final messenger = ScaffoldMessenger.of(context);
    final reason = await askReportReason(context);
    if (reason == null) return;
    try {
      await widget.core.reportUser(_user, reason);
      messenger.showSnackBar(const SnackBar(content: Text('Report sent')));
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  /// Blocks or unblocks this member (moderation: Block a user; app-ui: Block and
  /// unblock a user). Blocking confirms it hides them on this device only.
  Future<void> _toggleBlock(bool block) async {
    final messenger = ScaffoldMessenger.of(context);
    final name = _names.of(_user);
    if (block && !await confirmBlock(context, name)) return;
    try {
      if (block) {
        await widget.core.blockUser(_user);
      } else {
        await widget.core.unblockUser(_user);
      }
      if (mounted) setState(() => _blocked = block);
      messenger.showSnackBar(
        typedSnackBar(block ? 'Blocked $name' : 'Unblocked $name'),
      );
    } catch (error) {
      messenger.showSnackBar(typedSnackBar(errorText(error)));
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final name = _names.of(_user);
    final devices = devicesText(widget.member.devices.length);
    // The member's about/status line, shown only when they have set one
    // (message-content: User-owned profiles). Already loaded via UserNames.
    final about = _loaded ? _names.about(_user) : null;
    return Scaffold(
      appBar: pageBar(title: const Text('Profile')),
      body: ListView(
        padding: const EdgeInsets.all(24),
        children: [
          Center(
            child: PresenceAvatar(
              key: const Key('member-avatar'),
              core: widget.core,
              user: _user,
              name: _loaded ? _names.short(_user) : _user.username,
              seed: _user.username,
              radius: 44,
            ),
          ),
          const SizedBox(height: 16),
          Text(
            _loaded ? name : _user.username,
            key: const Key('member-name'),
            textAlign: TextAlign.center,
            style: asTyped(context, Theme.of(context).textTheme.titleLarge),
          ),
          const SizedBox(height: 4),
          Text(
            _blocked ? '$devices · blocked' : devices,
            key: const Key('member-devices'),
            textAlign: TextAlign.center,
            style: Theme.of(
              context,
            ).textTheme.bodyMedium?.copyWith(color: scheme.onSurfaceVariant),
          ),
          if (_loaded && _names.pet(_user) != null) ...[
            const SizedBox(height: 12),
            Center(
              child: MemberPetIndicator(
                key: const Key('member-pet'),
                core: widget.core,
                pet: _names.pet(_user)!,
                size: 72,
              ),
            ),
            const SizedBox(height: 4),
            Text(
              _names.pet(_user)!.band == null
                  ? _names.pet(_user)!.name
                  : '${_names.pet(_user)!.name} is '
                        '${petBandLabel(_names.pet(_user)!.band!)}',
              key: const Key('member-pet-label'),
              textAlign: TextAlign.center,
              style: asTyped(
                context,
                Theme.of(context).textTheme.bodyMedium?.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
            ),
          ],
          if (about != null) ...[
            const SizedBox(height: 12),
            Text(
              about,
              key: const Key('member-about'),
              textAlign: TextAlign.center,
              style: asTyped(
                context,
                Theme.of(context).textTheme.bodyMedium?.copyWith(
                  color: scheme.onSurfaceVariant,
                  fontStyle: FontStyle.italic,
                ),
              ),
            ),
          ],
          if (_retrust)
            MaterialBanner(
              key: const Key('profile-retrust-banner'),
              content: Text(
                "⚠️ ${_names.short(_user)}'s safety number changed. "
                'Re-trust to continue.',
                style: asTyped(context),
              ),
              actions: [
                TextButton(
                  key: const Key('profile-retrust'),
                  onPressed: () async {
                    try {
                      await retrustUser(
                        context,
                        widget.core,
                        _user,
                        _names.short(_user),
                      );
                    } catch (error) {
                      if (mounted) _tell(errorText(error));
                    }
                    await _load();
                  },
                  child: const Text('Re-trust'),
                ),
              ],
            ),
          if (badgeStyle(_verified, scheme) != null) ...[
            const SizedBox(height: 8),
            Center(child: VerifiedBadge(status: _verified)),
          ],
          const SizedBox(height: 16),
          SafetyNumberTile(
            core: widget.core,
            user: _user,
            name: _loaded ? _names.short(_user) : _user.username,
          ),
          const SizedBox(height: 16),
          FilledButton.icon(
            key: ValueKey('message-${_user.username}'),
            onPressed: _blocked ? null : _message,
            icon: const Icon(Icons.chat_bubble_outline),
            label: const Text('Message'),
          ),
          const SizedBox(height: 8),
          OutlinedButton.icon(
            key: ValueKey('share-${_user.username}'),
            onPressed: () => shareMention(
              context,
              widget.core,
              MentionTarget.user(user: _user),
              _names.short(_user),
            ),
            icon: const Icon(Icons.share_outlined),
            label: const Text('Share'),
          ),
          const SizedBox(height: 8),
          OutlinedButton.icon(
            key: ValueKey('report-${_user.username}'),
            onPressed: _report,
            icon: const Icon(Icons.flag_outlined),
            label: const Text('Report'),
          ),
          const SizedBox(height: 8),
          if (_blocked)
            OutlinedButton.icon(
              key: ValueKey('unblock-${_user.username}'),
              onPressed: () => _toggleBlock(false),
              icon: const Icon(Icons.block),
              label: const Text('Unblock'),
            )
          else
            OutlinedButton.icon(
              key: ValueKey('block-${_user.username}'),
              onPressed: () => _toggleBlock(true),
              icon: const Icon(Icons.block),
              label: Text('Block', style: TextStyle(color: scheme.error)),
            ),
        ],
      ),
    );
  }
}
