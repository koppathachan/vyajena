// app-shell: Contacts tab. The server's members, each one compact tile: an
// avatar (a "YOU" tag at its top-left, an "ADMIN" tag at its bottom-right), the
// name on its own line and — on its own line under the name, muted — the
// member's `about` (omitted when none; never the device count, which is on the
// member profile; under-name layout per change `contact-about-visibility`,
// superseding the earlier inline-beside-the-name placement); tapping another member opens that member's
// profile (app-shell: Member profile), from which Message opens or starts the DM,
// and tapping yourself opens Profile — so a tap never does nothing (app-ui: Contact
// tap). The admin's device also offers Invite, New group and the other admin
// actions, at the top as a square of four square tiles; no other device shows
// any of them.
import 'dart:async';

import 'package:flutter/material.dart';

import '../admin/create_named_group_screen.dart';
import '../admin/server_admins_screen.dart';
import '../app/arcade/arcade_border.dart';
import '../app/arcade/tokens.dart';
import '../app/arcade/balls.dart';
import '../app/arcade/motion.dart';
import '../app/arcade/sketch.dart';
import '../app/errors.dart';
import '../app/names.dart';
import '../app/routes.dart';
import '../app/shell_app_bar.dart';
import '../app/theme.dart';
import '../chat/group_screen.dart';
import '../core/core_service.dart';
import '../shell/desktop_pane.dart';
import '../pet/member_pet_indicator.dart';
import '../shell/avatars.dart';
import '../shell/inline_title.dart';
import 'member.dart';
import 'member_profile_screen.dart';

/// What a contact tap says when the server does not offer DMs (yet).
const dmsUnavailableText =
    'Direct messages are not available yet. Try again once connected.';

/// The Contacts tab.
class ContactsTab extends StatefulWidget {
  const ContactsTab({
    super.key,
    required this.core,
    required this.admin,
    this.onOpenProfile,
  });

  final CoreService core;

  /// Whether this device's user is the admin.
  final bool admin;

  /// Opens the Profile tab (tapping your own row).
  final VoidCallback? onOpenProfile;

  @override
  State<ContactsTab> createState() => _ContactsTabState();
}

class _ContactsTabState extends State<ContactsTab> {
  late final UserNames _names = UserNames(widget.core);
  List<MemberUser>? _members;
  UserRef? _admin;
  String? _error;
  bool _groups = false;
  bool _serverAdmin = false;
  StreamSubscription<CoreEvent>? _subscription;

  @override
  void initState() {
    super.initState();
    _subscription = widget.core.events.listen((event) {
      if (event case CoreEvent_ProfileChanged(:final user)) {
        _names.forget(user);
        _load();
      } else if (event is CoreEvent_MembersChanged) {
        _load();
      }
    });
    // What the admin may do (named groups) and who the admin is can settle when
    // the device connects, after this tab first loaded: look again on every
    // change.
    widget.core.connection.addListener(_load);
    _load();
  }

  @override
  void dispose() {
    widget.core.connection.removeListener(_load);
    _subscription?.cancel();
    super.dispose();
  }

  /// A tap on a member always answers: your own row opens Profile, another
  /// member's opens that member's profile (app-shell: Member profile), where a
  /// Message button opens the DM — so the tap never does nothing even before the
  /// device has learnt whether DMs are offered.
  Future<void> _tapMember(MemberUser m) async {
    if (_isMe(m.user)) {
      final open = widget.onOpenProfile;
      if (open != null) {
        open();
      } else {
        _tell('This is you.');
      }
      return;
    }
    // desktop-macos-shell: Two-pane desktop layout — in the detail pane.
    final pane = DesktopPane.maybeOf(context);
    if (pane != null) {
      pane.openMember(m);
      return;
    }
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => MemberProfileScreen(core: widget.core, member: m),
      ),
    );
  }

  void _tell(String text) => ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(text)));

  Future<void> _load() async {
    try {
      final members = byUser(await widget.core.members());
      await _names.load(members.map((m) => m.user));
      final adminUser = await widget.core.adminUser();
      final groups = await widget.core.namedGroupsAvailable();
      final serverAdmin = await widget.core.isServerAdmin();
      if (mounted) {
        setState(() {
          _members = members;
          _admin = adminUser;
          _groups = groups;
          _serverAdmin = serverAdmin;
          _error = null;
        });
      }
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    }
  }

  bool _isMe(UserRef user) {
    final me = widget.core.user.value;
    return me != null &&
        me.username == user.username &&
        me.serverId == user.serverId;
  }

  Future<void> _newGroup() async {
    final chatId = await Navigator.of(context).push<int>(
      MaterialPageRoute<int>(
        builder: (_) => CreateNamedGroupScreen(core: widget.core),
      ),
    );
    if (chatId != null && mounted) {
      await showGroup(context, widget.core, chatId, admin: widget.admin);
    }
  }

  /// One admin action: a square tile, its icon over its label.
  Widget _action(String key, IconData icon, String label, VoidCallback onTap) {
    final scheme = Theme.of(context).colorScheme;
    final box = sketchBox(
      rough: context.arcade.rough,
      radius: context.arcade.radius,
      fill: scheme.primary,
      border: scheme.outline,
      shadow: 3,
      seed: sketchSeed(key),
    );
    return AspectRatio(
      aspectRatio: 1,
      child: Askew(
        seed: sketchSeed(key),
        degrees: 2,
        child: Material(
          type: MaterialType.transparency,
          child: InkWell(
            key: Key(key),
            onTap: onTap,
            customBorder: box.shape,
            child: Ink(
              decoration: box,
              padding: const EdgeInsets.all(4),
              child: Column(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  Icon(icon, size: 24, color: scheme.onPrimary),
                  const SizedBox(height: 4),
                  Flexible(
                    child: Text(
                      label,
                      textAlign: TextAlign.center,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: Theme.of(
                        context,
                      ).textTheme.labelSmall?.copyWith(color: scheme.onPrimary),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  /// The admin's actions at the top of the tab: square tiles up to
  /// [adminTilesPerRow] to a row across the tab's width, so eight take two
  /// rows on a 375 pt wide phone (app-shell: Contacts tab). A short last row
  /// keeps its tiles the full rows' size.
  Widget _adminSquare() {
    final tiles = <Widget>[
      _action(
        'contacts-invite',
        Icons.person_add_alt_1,
        'Invite a user',
        () => Navigator.of(context).pushNamed(Routes.invite),
      ),
      _action(
        'contacts-invites',
        Icons.mail_outline,
        'Invites',
        () => Navigator.of(context).pushNamed(Routes.invites),
      ),
      if (_groups)
        _action('contacts-new-group', Icons.group_add, 'New group', _newGroup),
      _action(
        'contacts-remove-user',
        Icons.person_remove_outlined,
        'Remove a user',
        () => Navigator.of(context).pushNamed(Routes.removeUser),
      ),
      // admin-roles: Server-admins. Only the owner promotes and demotes.
      if (widget.admin)
        _action(
          'contacts-server-admins',
          Icons.admin_panel_settings_outlined,
          'Server admins',
          () => Navigator.of(context).push(
            MaterialPageRoute<void>(
              builder: (_) => ServerAdminsScreen(core: widget.core),
            ),
          ),
        ),
    ];
    Widget slot(int i) =>
        Expanded(child: i < tiles.length ? tiles[i] : const SizedBox.shrink());
    Widget row(int start) => Row(
      children: [
        for (var i = start; i < start + adminTilesPerRow; i++) ...[
          if (i > start) const SizedBox(width: adminTileGap),
          slot(i),
        ],
      ],
    );
    return Center(
      key: const Key('contacts-admin-square'),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: adminSquareSize),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (var i = 0; i < tiles.length; i += adminTilesPerRow) ...[
                if (i > 0) const SizedBox(height: adminTileGap),
                row(i),
              ],
            ],
          ),
        ),
      ),
    );
  }

  Widget _member(MemberUser m) {
    final me = _isMe(m.user);
    final scheme = Theme.of(context).colorScheme;
    final name = _names.short(m.user);
    // The group names its admin to every member (core.adminUser); this
    // device's own admin status covers the moment before it has joined.
    final named = _admin;
    final admin =
        (named != null &&
            named.username == m.user.username &&
            named.serverId == m.user.serverId) ||
        (me && widget.admin);
    final about = _names.about(m.user);
    final pet = _names.pet(m.user);
    return ListTile(
      key: ValueKey('contact-${m.user.username}'),
      dense: true,
      visualDensity: compactRowDensity,
      minVerticalPadding: compactRowPadding,
      minTileHeight: context.arcade.bouncy ? ballRowHeight : null,
      // manual-presence: Presence indicator on avatars.
      // Arcade motion: each contact's icon bobs on its own beat, askew.
      leading: ArcadeFloat(
        distance: 3,
        phase: floatPhase('contact-${m.user.username}'),
        child: Askew(
          seed: sketchSeed(m.user.username),
          degrees: 3,
          child: Stack(
            clipBehavior: Clip.none,
            children: [
              PresenceAvatar(
                core: widget.core,
                user: m.user,
                name: name,
                seed: m.user.username,
                radius: context.arcade.bouncy
                    ? ballRowRadius
                    : compactAvatarRadius,
                dotOnTop: true,
              ),
              if (me)
                Positioned(
                  left: -4,
                  top: -4,
                  child: _Tag(
                    'YOU',
                    key: ValueKey('you-${m.user.username}'),
                    fill: scheme.primary,
                    color: scheme.onPrimary,
                  ),
                ),
              if (admin)
                Positioned(
                  right: -6,
                  bottom: -4,
                  child: _Tag(
                    'ADMIN',
                    key: ValueKey('admin-badge-${m.user.username}'),
                    fill: adminTagColor,
                    color: Colors.white,
                  ),
                ),
            ],
          ),
        ),
      ),
      // The `about` on its own line under the name; omitted when there is none.
      title: InlineTitle(
        name: name,
        subtitle: about == null ? null : InlineAbout(about),
      ),
      trailing: pet == null
          ? null
          : MemberPetIndicator(
              key: ValueKey('contact-pet-${m.user.username}'),
              core: widget.core,
              pet: pet,
            ),
      onTap: () => _tapMember(m),
    );
  }

  @override
  Widget build(BuildContext context) {
    final members = _members;
    return Scaffold(
      appBar: shellAppBar(widget.core, title: 'Contacts'),
      body: switch ((members, _error)) {
        (_, final String error) => Center(child: Text(error)),
        (null, _) => const SizedBox.shrink(),
        (final List<MemberUser> members, _) => ListView(
          children: arcadeEntrances([
            // TODO(replace-user): the admin's "Replace user" entry goes here
            // once that change ships; it is not offered before then.
            if (widget.admin || _serverAdmin) ...[
              _adminSquare(),
              const SketchDivider(seed: 5),
            ],
            for (final m in members) _member(m),
          ]),
        ),
      },
    );
  }
}

/// The admin tag's green. A non-token accent on purpose (verified with the
/// owner): it must read as "admin", apart from the YOU tag's accent colour.
const adminTagColor = Color(0xFF2E9E5B);

/// The most admin action tiles to a row.
const adminTilesPerRow = 4;

/// The space between admin action tiles.
const adminTileGap = 12.0;

/// The widest an admin action tile grows.
const adminTileMax = 96.0;

/// The widest the admin's block of action tiles grows: a full row of
/// [adminTileMax] tiles and its padding.
const adminSquareSize =
    adminTilesPerRow * adminTileMax +
    (adminTilesPerRow - 1) * adminTileGap +
    32;

/// The avatar tags' type size: small enough to sit on a corner without
/// covering the avatar.
const avatarTagFontSize = 5.0;

/// A small all-caps pixel tag on an avatar corner ("YOU", "ADMIN").
class _Tag extends StatelessWidget {
  const _Tag(this.label, {super.key, required this.fill, required this.color});

  final String label;
  final Color fill;
  final Color color;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 2, vertical: 1.5),
    decoration: sketchBox(
      rough: context.arcade.rough,
      radius: context.arcade.radius,
      fill: fill,
      border: Theme.of(context).colorScheme.outline,
      width: 0.75,
      seed: sketchSeed('tag-$label'),
    ),
    child: Text(
      label,
      style: TextStyle(
        fontFamily: labelFont(context.arcade),
        fontFamilyFallback: bodyFontFallback,
        shadows: const <Shadow>[],
        fontSize: avatarTagFontSize,
        height: 1,
        letterSpacing: 0.2,
        color: color,
      ),
    ),
  );
}
