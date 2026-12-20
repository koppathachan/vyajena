// app-ui: Profile and members. This user's display name and about text;
// the username is shown read-only (the admin chose it).
//
// app-shell: Profile tab. Embedded in the bottom navigation it also shows the
// server info (server id and connection state) and the settings entries, and
// stays open after a save instead of closing.
import 'dart:async';

import 'package:flutter/material.dart';

import '../app/connection_indicator.dart';
import '../app/arcade/app_theme.dart';
import '../app/arcade/motion.dart';
import '../app/desktop_settings.dart';
import '../app/errors.dart';
import '../app/platform.dart';
import '../app/theme_mode.dart';
import '../app/routes.dart';
import '../app/shell_app_bar.dart';
import '../core/core_service.dart';
import '../pet/pet_card.dart';
import '../shell/avatars.dart';
import 'safety_screen.dart';

/// The server as the Profile tab shows it: "Family (chat.example.org)", or the
/// server id alone when the server has no display name (app-shell: Profile
/// tab). The id is always shown, so a name cannot pass for another server.
String serverLabel(String displayName, String serverId) {
  final name = displayName.trim();
  if (name.isEmpty) return serverId;
  return '$name ($serverId)';
}

/// Edit this user's profile.
/// What the games switch says while games are on (hidden-game-groups: The
/// games switch is the only consent).
const gamesRefereedText =
    'Games in a chat are refereed: the referee sees the game moves and who is '
    'in the chat.';

class ProfileScreen extends StatefulWidget {
  const ProfileScreen({
    super.key,
    required this.core,
    this.embedded = false,
    this.admin = false,
  });

  final CoreService core;

  /// Whether this is the Profile tab (app-shell) rather than the pushed
  /// screen.
  final bool embedded;

  /// Whether this device's user is the admin.
  final bool admin;

  @override
  State<ProfileScreen> createState() => _ProfileScreenState();
}

class _ProfileScreenState extends State<ProfileScreen> {
  final _name = TextEditingController();
  final _about = TextEditingController();
  bool _loaded = false;
  bool _saving = false;
  String? _error;

  /// Whether whole-app mute is on (notification-prefs: Mute the whole app).
  bool _appMuted = false;

  /// Guards the mute switch while a toggle is in flight.
  bool _muteBusy = false;
  GamePushSetting _gamePush = GamePushSetting.myTurn;
  bool _gamePushBusy = false;

  /// Guards the presence switch while a toggle is in flight.
  bool _presenceBusy = false;

  /// no-games: whether this user turned games off, and whether a toggle is in
  /// flight.
  bool _gamesOff = false;
  bool _gamesBusy = false;

  /// hidden-game-groups: Games need the server's referee. Whether the server
  /// offers games; the Games switch shows only when it does.
  bool _gamesOffered = false;

  /// desktop-macos-shell: the macOS launch-at-login setting. [_launchSupported]
  /// is false off macOS and on macOS < 13 (no SMAppService), where the toggle is
  /// shown disabled; [_launchAtLogin] is the live login-item state.
  final DesktopSettings _desktop = const DesktopSettings();
  bool _launchSupported = false;
  bool _launchAtLogin = false;
  bool _launchBusy = false;

  /// Whether this device holds the user identity key (the user's first device):
  /// logging it out loses the account's identity, so the Log out action guards
  /// it (app-ui: Log out this device). Null until loaded; the action stays
  /// disabled until then so it can never log out an identity device unguarded.
  bool? _holdsIdentity;

  /// The agreed shared-secret question on this user's invite, if any and not yet
  /// answered (invite-verified-identity): drives the "Verify yourself" entry.
  String? _pendingChallenge;
  StreamSubscription<CoreEvent>? _subscription;

  @override
  void initState() {
    super.initState();
    // Keep the mute switch in step with changes from this or another device.
    _subscription = widget.core.events.listen((event) {
      if (event is CoreEvent_MutePrefsChanged) _loadMuted();
      if (event is CoreEvent_ProfileChanged) _loadGamesOff();
    });
    _load();
    _loadMuted();
    _loadGamePush();
    _loadGamesOff();
    _loadHoldsIdentity();
    _loadChallenge();
    if (isDesktop) _loadLaunchAtLogin();
  }

  /// invite-verified-identity: whether this user's invite carried a shared-secret
  /// question to answer. Best-effort; leaves the entry hidden if unknown.
  Future<void> _loadChallenge() async {
    try {
      final question = await widget.core.challengeQuestion();
      if (mounted) setState(() => _pendingChallenge = question);
    } on Object {
      // Offline or none: leave the entry hidden.
    }
  }

  Future<void> _loadLaunchAtLogin() async {
    final supported = await _desktop.launchAtLoginSupported();
    final on = supported && await _desktop.launchAtLogin();
    if (mounted) {
      setState(() {
        _launchSupported = supported;
        _launchAtLogin = on;
      });
    }
  }

  Future<void> _setLaunchAtLogin(bool enabled) async {
    setState(() => _launchBusy = true);
    try {
      final result = await _desktop.setLaunchAtLogin(enabled);
      if (mounted) setState(() => _launchAtLogin = result);
    } finally {
      if (mounted) setState(() => _launchBusy = false);
    }
  }

  Future<void> _loadHoldsIdentity() async {
    try {
      final holds = await widget.core.holdsIdentityKey();
      if (mounted) setState(() => _holdsIdentity = holds);
    } on Object {
      // Leave it null; the Log out action stays disabled until it is known.
    }
  }

  @override
  void dispose() {
    _subscription?.cancel();
    _name.dispose();
    _about.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final user = widget.core.user.value;
    if (user == null) return;
    final profile = await widget.core.profile(user);
    if (!mounted) return;
    setState(() {
      _name.text = profile.displayName ?? '';
      _about.text = profile.about ?? '';
      _loaded = true;
    });
  }

  Future<void> _loadMuted() async {
    try {
      final muted = await widget.core.appMuted();
      if (mounted) setState(() => _appMuted = muted);
    } on Object {
      // Leave the last known value; the switch is not critical.
    }
  }

  Future<void> _setAppMuted(bool muted) async {
    setState(() => _muteBusy = true);
    try {
      await widget.core.setAppMuted(muted);
      if (mounted) setState(() => _appMuted = muted);
    } catch (error) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(SnackBar(content: Text(errorText(error))));
      }
    } finally {
      if (mounted) setState(() => _muteBusy = false);
    }
  }

  Future<void> _loadGamePush() async {
    try {
      final setting = await widget.core.gamePushSetting();
      if (mounted) setState(() => _gamePush = setting);
    } on Object {
      // Leave the default; the choice is not critical.
    }
  }

  /// game-push: Each user chooses every move or my turn.
  Future<void> _setGamePush(GamePushSetting setting) async {
    setState(() => _gamePushBusy = true);
    try {
      await widget.core.setGamePushSetting(setting);
      if (mounted) setState(() => _gamePush = setting);
    } catch (error) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(SnackBar(content: Text(errorText(error))));
      }
    } finally {
      if (mounted) setState(() => _gamePushBusy = false);
    }
  }

  /// manual-presence: Toggle your status on the Profile screen.
  Future<void> _setOnline(bool online) async {
    setState(() => _presenceBusy = true);
    try {
      await widget.core.setMyPresence(online);
    } catch (error) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(SnackBar(content: Text(errorText(error))));
      }
    } finally {
      if (mounted) setState(() => _presenceBusy = false);
    }
  }

  Future<void> _loadGamesOff() async {
    try {
      final off = await widget.core.gamesOff();
      final offered = await widget.core.gamesOffered();
      if (mounted && (off != _gamesOff || offered != _gamesOffered)) {
        setState(() {
          _gamesOff = off;
          _gamesOffered = offered;
        });
      }
    } on Object {
      // Not readable yet: the switch shows games on.
    }
  }

  /// no-games: A user can turn games off. Turning them off is refused while
  /// the user administers a game group, and otherwise confirms first, naming
  /// the unfinished games it resigns; turning them back on needs no
  /// confirmation.
  Future<void> _setGamesOn(bool on) async {
    final messenger = ScaffoldMessenger.of(context);
    setState(() => _gamesBusy = true);
    try {
      if (!on) {
        final groups = await widget.core.gameGroupsAdministered();
        if (!mounted) return;
        if (groups.isNotEmpty) {
          await showDialog<void>(
            context: context,
            builder: (context) => AlertDialog(
              key: const Key('games-off-admin'),
              title: const Text('Games stay on'),
              content: Text(
                'You are an admin of ${groups.join(', ')}. Close '
                '${groups.length == 1 ? 'it' : 'them'} or hand admin to a '
                'co-admin first.',
              ),
              actions: [
                TextButton(
                  onPressed: () => Navigator.of(context).pop(),
                  child: const Text('OK'),
                ),
              ],
            ),
          );
          return;
        }
        final unfinished = await widget.core.unfinishedGames();
        if (!mounted) return;
        final count = unfinished.length;
        final confirmed = await showDialog<bool>(
          context: context,
          builder: (context) => AlertDialog(
            key: const Key('games-off-confirm'),
            title: const Text('Turn games off?'),
            content: Text(
              count == 0
                  ? 'Other members will see that you do not play games.'
                  : 'You will resign $count unfinished '
                        '${count == 1 ? 'game' : 'games'}. Other members '
                        'will see that you do not play games.',
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.of(context).pop(false),
                child: const Text('Cancel'),
              ),
              FilledButton(
                key: const Key('games-off-confirm-button'),
                onPressed: () => Navigator.of(context).pop(true),
                child: const Text('Turn off'),
              ),
            ],
          ),
        );
        if (confirmed != true) return;
      }
      await widget.core.setGamesOff(!on);
      if (mounted) setState(() => _gamesOff = !on);
    } catch (error) {
      messenger.showSnackBar(SnackBar(content: Text(errorText(error))));
    } finally {
      if (mounted) setState(() => _gamesBusy = false);
    }
  }

  static String? _orNull(String text) =>
      text.trim().isEmpty ? null : text.trim();

  Future<void> _save() async {
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      await widget.core.setProfile(
        displayName: _orNull(_name.text),
        about: _orNull(_about.text),
      );
      if (!mounted) return;
      if (widget.embedded) {
        // Drop the keyboard: on the Profile tab it covers the shell's bottom
        // navigation, so leaving it up after a save traps the user with no way
        // back to Chats (app-shell: Profile tab).
        FocusScope.of(context).unfocus();
        setState(() => _saving = false);
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(const SnackBar(content: Text('Profile saved')));
      } else {
        // Confirm the save on the way out too (not just on the embedded tab):
        // the app-level ScaffoldMessenger owns the SnackBar, so it survives
        // this screen popping and shows on the screen we return to.
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(const SnackBar(content: Text('Profile saved')));
        Navigator.of(context).pop();
      }
    } catch (error) {
      if (mounted) {
        setState(() {
          _saving = false;
          _error = errorText(error);
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final user = widget.core.user.value;
    return Scaffold(
      appBar: widget.embedded
          ? shellAppBar(widget.core, title: 'Profile')
          : AppBar(title: const Text('Profile')),
      // On the Profile tab the keyboard hides the shell's bottom navigation,
      // so tapping outside a field must dismiss it to get back to Chats
      // (app-shell: Profile tab).
      body: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: () => FocusScope.of(context).unfocus(),
        child: ListView(
          key: const Key('profile-list'),
          padding: const EdgeInsets.all(16),
          children: arcadeEntrances([
            if (widget.embedded && user != null) ...[
              // The Pet card is the top of the screen, where the avatar was
              // (activity-pet: Pet card shows the live state, design D12).
              PetCard(
                key: const Key('profile-pet'),
                core: widget.core,
                avatar: NameAvatar(
                  key: const Key('profile-header-avatar'),
                  name: _name.text.trim().isEmpty ? user.username : _name.text,
                  seed: user.username,
                  radius: 44,
                ),
              ),
              const SizedBox(height: 16),
            ],
            TextFormField(
              key: const Key('username'),
              initialValue: user == null ? '' : userText(user),
              readOnly: true,
              enabled: false,
              decoration: const InputDecoration(
                labelText: 'Username',
                helperText: 'Chosen by the admin; it cannot be changed.',
              ),
            ),
            const SizedBox(height: 16),
            TextField(
              key: const Key('displayName'),
              controller: _name,
              enabled: _loaded,
              decoration: const InputDecoration(
                labelText: 'Display name',
                border: OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 16),
            TextField(
              key: const Key('about'),
              controller: _about,
              enabled: _loaded,
              minLines: 2,
              maxLines: 4,
              decoration: const InputDecoration(
                labelText: 'About',
                border: OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 16),
            Align(
              alignment: Alignment.centerRight,
              child: FilledButton(
                onPressed: _loaded && !_saving ? _save : null,
                child: const Text('Save'),
              ),
            ),
            if (_error case final error?)
              Text(
                error,
                style: TextStyle(color: Theme.of(context).colorScheme.error),
              ),
            if (widget.embedded) ...[..._serverAndSettings(context, user)],
          ]),
        ),
      ),
    );
  }

  /// desktop-macos-shell (Menu-bar presence and launch-at-login): the Desktop
  /// settings section, shown only on macOS. The launch-at-login toggle lets the
  /// app start with the Mac so its connection is live without the user opening
  /// it; it is disabled where the OS cannot register a login item.
  List<Widget> _desktopSettings(BuildContext context) => [
    Text('Desktop', style: Theme.of(context).textTheme.titleSmall),
    SwitchListTile(
      key: const Key('launch-at-login'),
      contentPadding: EdgeInsets.zero,
      secondary: const Icon(Icons.power_settings_new_outlined),
      title: const Text('Launch at login'),
      subtitle: Text(
        _launchSupported
            ? 'Start Vyajena when you log in so messages arrive without opening '
                  'it.'
            : 'Needs macOS 13 or later.',
      ),
      value: _launchAtLogin,
      onChanged: (_launchSupported && !_launchBusy) ? _setLaunchAtLogin : null,
    ),
    const SizedBox(height: 8),
  ];

  /// app-ui: Arcade look. The Auto/Light/Dark choice; Auto follows the phone.
  List<Widget> _appearance(BuildContext context) {
    final theme = ThemeModeScope.maybeOf(context);
    if (theme == null) return const [];
    return [
      Text('Appearance', style: Theme.of(context).textTheme.titleSmall),
      const SizedBox(height: 8),
      ValueListenableBuilder<ThemeMode>(
        valueListenable: theme,
        builder: (context, mode, _) => SegmentedButton<ThemeMode>(
          key: const Key('theme-mode'),
          showSelectedIcon: false,
          segments: const [
            ButtonSegment(value: ThemeMode.system, label: Text('Auto')),
            ButtonSegment(value: ThemeMode.light, label: Text('Light')),
            ButtonSegment(value: ThemeMode.dark, label: Text('Dark')),
          ],
          selected: {mode},
          onSelectionChanged: (chosen) => unawaited(theme.choose(chosen.first)),
        ),
      ),
      const SizedBox(height: 16),
      // app-ui: Theme choice. A theme is the look and its colours together.
      Text('Theme', style: Theme.of(context).textTheme.titleSmall),
      const SizedBox(height: 8),
      ValueListenableBuilder<AppTheme>(
        valueListenable: theme.theme,
        builder: (context, chosen, _) => SegmentedButton<AppTheme>(
          key: const Key('app-theme'),
          showSelectedIcon: false,
          segments: [
            for (final t in AppTheme.values)
              ButtonSegment(
                value: t,
                label: Text(t.label, key: Key('app-theme-${t.name}')),
              ),
          ],
          selected: {chosen},
          onSelectionChanged: (picked) =>
              unawaited(theme.chooseTheme(picked.first)),
        ),
      ),
      const SizedBox(height: 16),
    ];
  }

  /// The server info and the settings entries (app-shell: Profile tab).
  List<Widget> _serverAndSettings(BuildContext context, UserRef? user) => [
    const SizedBox(height: 24),
    ..._appearance(context),
    if (isDesktop) ..._desktopSettings(context),
    Text('Presence', style: Theme.of(context).textTheme.titleSmall),
    // manual-presence: Toggle your status on the Profile screen. A sliding
    // toggle the user flips on to appear Online (green) and off to appear
    // Offline (red). Manual and durable: it is never derived from the
    // connection, and others see whatever the user chose.
    ValueListenableBuilder<PresenceStatus>(
      valueListenable: widget.core.myPresence,
      builder: (context, status, _) {
        final online = status == PresenceStatus.online;
        return SwitchListTile(
          key: const Key('presence-toggle'),
          contentPadding: EdgeInsets.zero,
          secondary: Icon(
            online ? Icons.circle : Icons.circle_outlined,
            color: online
                ? presenceOnlineColor
                : Theme.of(context).colorScheme.error,
          ),
          title: const Text('Appear online'),
          subtitle: Text(
            online
                ? 'Others see you as online until you turn this off.'
                : 'Others see you as offline.',
          ),
          value: online,
          onChanged: _presenceBusy ? null : _setOnline,
        );
      },
    ),
    // hidden-game-groups: Games need the server's referee.
    if (_gamesOffered) ...[
      const SizedBox(height: 8),
      Text('Games', style: Theme.of(context).textTheme.titleSmall),
      // no-games: A user can turn games off. On by default; others see the
      // setting. hidden-game-groups: The games switch is the only consent, so it
      // says that games in a chat are refereed.
      SwitchListTile(
        key: const Key('games-toggle'),
        contentPadding: EdgeInsets.zero,
        secondary: const Icon(Icons.grid_4x4_outlined),
        title: const Text('Games'),
        subtitle: Text(
          _gamesOff
              ? 'Games are hidden. Other members see that you do not play games.'
              : '$gamesRefereedText Turning games off shows other members that '
                    'you do not play games.',
        ),
        value: !_gamesOff,
        onChanged: _gamesBusy ? null : _setGamesOn,
      ),
    ],
    const SizedBox(height: 8),
    Text('Notifications', style: Theme.of(context).textTheme.titleSmall),
    // notification-prefs: Mute the whole app. A single switch; while on, every
    // conversation is silenced, overriding the per-conversation mutes.
    SwitchListTile(
      key: const Key('mute-all-notifications'),
      contentPadding: EdgeInsets.zero,
      secondary: const Icon(Icons.notifications_off_outlined),
      title: const Text('Mute all notifications'),
      subtitle: Text(
        _appMuted
            ? 'Every conversation is silenced, overriding per-chat settings.'
            : 'Silence every conversation at once.',
      ),
      value: _appMuted,
      onChanged: _muteBusy ? null : _setAppMuted,
    ),
    // app-ui: Notifications show the per-conversation count and type (such as
    // "3 new in Work") — never a sender or any message text. There is no
    // per-device detail level to choose.
    ListTile(
      contentPadding: EdgeInsets.zero,
      leading: const Icon(Icons.notifications_outlined),
      title: const Text('Notification detail'),
      subtitle: const Text(
        'Shows how many are new and where, such as “3 new in Work”. '
        'Never who sent them or what they say.',
      ),
    ),
    // game-push: Each user chooses every move or my turn. Sent only to the
    // referees of the user's game groups, never to the chat server.
    ListTile(
      key: const Key('game-notifications'),
      contentPadding: EdgeInsets.zero,
      leading: const Icon(Icons.sports_esports_outlined),
      title: const Text('Game notifications'),
      subtitle: Padding(
        padding: const EdgeInsets.only(top: 8),
        child: SegmentedButton<GamePushSetting>(
          segments: const [
            ButtonSegment(
              value: GamePushSetting.myTurn,
              label: Text('My turn'),
            ),
            ButtonSegment(
              value: GamePushSetting.everyMove,
              label: Text('Every move'),
            ),
          ],
          selected: {_gamePush},
          onSelectionChanged: _gamePushBusy
              ? null
              : (selected) => _setGamePush(selected.first),
        ),
      ),
    ),
    const SizedBox(height: 8),
    Text('Server', style: Theme.of(context).textTheme.titleSmall),
    ListTile(
      key: const Key('server-id'),
      contentPadding: EdgeInsets.zero,
      leading: const Icon(Icons.dns_outlined),
      title: const Text('Server id'),
      subtitle: ValueListenableBuilder<String>(
        valueListenable: widget.core.serverDisplayName,
        builder: (context, name, _) =>
            Text(serverLabel(name, user?.serverId ?? '')),
      ),
    ),
    ValueListenableBuilder<ConnectionStatus>(
      valueListenable: widget.core.connection,
      builder: (context, status, _) => ListTile(
        key: const Key('server-connection'),
        contentPadding: EdgeInsets.zero,
        leading: Icon(ConnectionIndicator.icon(status)),
        title: const Text('Connection'),
        subtitle: Text(ConnectionIndicator.label(status)),
      ),
    ),
    const SizedBox(height: 8),
    Text('Settings', style: Theme.of(context).textTheme.titleSmall),
    // invite-verified-identity: the joiner answers the admin's agreed question
    // for the stronger badge; shown only while a question is pending.
    if (_pendingChallenge != null)
      ListTile(
        key: const Key('settings-verify-self'),
        contentPadding: EdgeInsets.zero,
        leading: const Icon(Icons.verified_outlined),
        title: const Text('Verify yourself'),
        subtitle: const Text(
          'Answer the admin\'s shared-secret question for a stronger badge.',
        ),
        onTap: () => Navigator.of(context).pushNamed(Routes.challengeAnswer),
      ),
    ListTile(
      key: const Key('settings-link-device'),
      contentPadding: EdgeInsets.zero,
      leading: const Icon(Icons.devices_outlined),
      title: const Text('Link a new device'),
      onTap: () => Navigator.of(context).pushNamed(Routes.approveLink),
    ),
    // your-devices: View your own devices and revoke any but the one in use.
    ListTile(
      key: const Key('settings-your-devices'),
      contentPadding: EdgeInsets.zero,
      leading: const Icon(Icons.smartphone_outlined),
      title: const Text('Your devices'),
      onTap: () => Navigator.of(context).pushNamed(Routes.yourDevices),
    ),
    // The standalone members list was retired by `shell-nav-consistency`: the
    // Contacts tab lists every member and a tap opens their profile (device count,
    // Message, report/block), so there is no "Members and devices" entry here.
    // moderation: Published moderation policy; app-ui: Safety and moderation
    // entry. How to report and block, the 24-hour commitment and the contact.
    ListTile(
      key: const Key('settings-safety'),
      contentPadding: EdgeInsets.zero,
      leading: const Icon(Icons.shield_outlined),
      title: const Text('Safety & moderation'),
      onTap: () => Navigator.of(context).push(
        MaterialPageRoute<void>(builder: (_) => const SafetyModerationScreen()),
      ),
    ),
    const SizedBox(height: 8),
    Text('Account', style: Theme.of(context).textTheme.titleSmall),
    // account-deletion: Deleting your account; The admin sees no self-delete.
    // The admin's entry is greyed-out with a note pointing to the operator
    // reset path; an ordinary member gets a working, destructive action.
    if (widget.admin)
      ListTile(
        key: const Key('settings-delete-account'),
        contentPadding: EdgeInsets.zero,
        enabled: false,
        leading: const Icon(Icons.delete_forever_outlined),
        title: const Text('Delete account'),
        subtitle: const Text(
          "The admin account can't be deleted from the app. To reset it, run "
          '`server admin-reset` on the server host (see admin-recovery).',
        ),
      )
    else
      ListTile(
        key: const Key('settings-delete-account'),
        contentPadding: EdgeInsets.zero,
        leading: Icon(
          Icons.delete_forever_outlined,
          color: Theme.of(context).colorScheme.error,
        ),
        title: Text(
          'Delete account',
          style: TextStyle(color: Theme.of(context).colorScheme.error),
        ),
        subtitle: const Text('Permanently delete your account and data.'),
        onTap: user == null ? null : () => _confirmDeleteAccount(user),
      ),
    // client-runtime: Logout clears local state and returns to first-run;
    // app-ui: Log out this device. Available on any device (it clears only
    // local state, it is not an account deletion), but the destructive case is
    // guarded on the client: the device that holds the user identity key loses
    // the account's identity, so the admin's identity device is blocked and
    // pointed to operator recovery, and a member's identity device gets a
    // blocking warning first (app-ui: Log out this device, design D2).
    ListTile(
      key: const Key('settings-log-out'),
      contentPadding: EdgeInsets.zero,
      leading: const Icon(Icons.logout),
      title: const Text('Log out'),
      subtitle: const Text(
        'Sign this device out and return to onboarding. Your account is kept.',
      ),
      onTap: user == null || _holdsIdentity == null
          ? null
          : () => _onLogOut(user),
    ),
  ];

  /// app-ui: Log out this device. Routes by whether this device holds the user
  /// identity key and whether this user is the admin (design D2): a linked
  /// device confirms and logs out; the admin's identity device is blocked and
  /// steered to operator recovery; a member's identity device warns first.
  Future<void> _onLogOut(UserRef user) async {
    final holdsIdentity = _holdsIdentity;
    if (holdsIdentity == null) return;
    // admin-roles: A lobby co-admin unblocks owner logout (design D11).
    var owner = false;
    if (holdsIdentity && widget.admin) {
      if (!await _lobbyHasAnotherAdmin(user)) {
        await _showAdminIdentityBlock();
        return;
      }
      owner = true;
    }
    if (!mounted) return;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) =>
          _LogOutDialog(identityDevice: holdsIdentity, owner: owner),
    );
    if (confirmed != true || !mounted) return;
    try {
      await widget.core.logout();
      // On success the core moves to the unregistered state and the app shows
      // onboarding; this screen is gone, so there is nothing more to do.
    } catch (error) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(SnackBar(content: Text(errorText(error))));
      }
    }
  }

  /// Whether the lobby's admin set names a user other than [user].
  Future<bool> _lobbyHasAnotherAdmin(UserRef user) async {
    try {
      final admins = await widget.core.groupAdmins(0);
      return admins.any(
        (a) => a.username != user.username || a.serverId != user.serverId,
      );
    } on Object {
      return false;
    }
  }

  /// The admin's identity device cannot log out in-app (it would drop the
  /// admin's sole identity key); recovery is an operator action, mirroring the
  /// in-app delete block (account-deletion: The admin cannot self-delete).
  Future<void> _showAdminIdentityBlock() => showDialog<void>(
    context: context,
    builder: (context) => AlertDialog(
      key: const Key('log-out-admin-blocked'),
      title: const Text("Can't log out this device"),
      content: const Text(
        "This is the admin's main device — the one that holds the admin's "
        "identity key. Logging it out would lock the admin out of the group. "
        'To reset the admin, run `server admin-reset` on the server host '
        '(see admin-recovery).',
      ),
      actions: [
        TextButton(
          key: const Key('log-out-admin-blocked-ok'),
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('OK'),
        ),
      ],
    ),
  );

  /// account-deletion: Deleting your account. Opens the irreversible-delete
  /// confirmation (type-to-confirm the username); on confirm calls the core,
  /// which wipes the device on success (the app then shows onboarding) and
  /// keeps the account on failure.
  Future<void> _confirmDeleteAccount(UserRef user) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => _DeleteAccountDialog(username: user.username),
    );
    if (confirmed != true || !mounted) return;
    try {
      await widget.core.deleteAccount();
      // On success the core moves to the unregistered state and the app shows
      // onboarding; this screen is gone, so there is nothing more to do.
    } catch (error) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(SnackBar(content: Text(errorText(error))));
      }
    }
  }
}

/// account-deletion: Deleting your account. The irreversible-delete
/// confirmation: it names what is deleted, that it is immediate and cannot be
/// undone, and requires the user to type their own username — the confirm
/// button stays disabled until the typed text matches, so no single tap deletes
/// the account.
class _DeleteAccountDialog extends StatefulWidget {
  const _DeleteAccountDialog({required this.username});

  final String username;

  @override
  State<_DeleteAccountDialog> createState() => _DeleteAccountDialogState();
}

class _DeleteAccountDialogState extends State<_DeleteAccountDialog> {
  final _confirm = TextEditingController();

  bool get _matches => _confirm.text.trim() == widget.username;

  @override
  void dispose() {
    _confirm.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final error = Theme.of(context).colorScheme.error;
    return AlertDialog(
      scrollable: true,
      title: const Text('Delete account'),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          const Text(
            'This permanently deletes your account and the data held for you: '
            'your groups and DMs on this device, and your key packages, push '
            'tokens, queued messages and uploaded media on the server. It is '
            'immediate and cannot be undone — there is no deactivation and no '
            'grace period. Messages other people have already received stay on '
            'their devices.',
          ),
          const SizedBox(height: 16),
          Text('Type your username "${widget.username}" to confirm.'),
          const SizedBox(height: 8),
          TextField(
            key: const Key('delete-account-confirm-field'),
            controller: _confirm,
            autofocus: true,
            autocorrect: false,
            enableSuggestions: false,
            decoration: const InputDecoration(
              border: OutlineInputBorder(),
              labelText: 'Username',
            ),
            onChanged: (_) => setState(() {}),
          ),
        ],
      ),
      actions: [
        TextButton(
          key: const Key('delete-account-cancel'),
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('delete-account-confirm'),
          style: FilledButton.styleFrom(backgroundColor: error),
          onPressed: _matches ? () => Navigator.of(context).pop(true) : null,
          child: const Text('Delete account'),
        ),
      ],
    );
  }
}

/// app-ui: Log out this device. The logout confirmation. On a linked
/// (non-identity) device it is a simple confirm; on a member's identity device
/// it carries a blocking warning that logging out loses the key that proves the
/// user's identity and signs new device links, so rejoining needs a fresh
/// invite (`reinvite-user`). The admin's identity device never reaches this
/// dialog — it is blocked and steered to operator recovery.
class _LogOutDialog extends StatelessWidget {
  const _LogOutDialog({required this.identityDevice, this.owner = false});

  /// Whether this device holds the user identity key (a member's first device).
  final bool identityDevice;

  /// Whether this is the owner-admin's identity device, allowed out because
  /// the lobby has another admin (admin-roles, design D11).
  final bool owner;

  @override
  Widget build(BuildContext context) {
    final error = Theme.of(context).colorScheme.error;
    return AlertDialog(
      key: const Key('log-out-dialog'),
      scrollable: true,
      title: const Text('Log out'),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          const Text(
            'This signs this device out and returns it to onboarding. Your '
            'account is kept — you can link this device again later from '
            'another of your devices.',
          ),
          if (owner) ...[
            const SizedBox(height: 16),
            Text(
              "This is the owner's main device — the one that holds the "
              "owner's identity key. Logging it out loses that key. The "
              "lobby's other admins keep running it, but coming back as the "
              'owner needs `server admin-reset` on the server host.',
              key: const Key('log-out-owner-warning'),
              style: TextStyle(color: error),
            ),
          ] else if (identityDevice) ...[
            const SizedBox(height: 16),
            Text(
              'This is your main device — the one that holds the key that '
              'proves your identity and approves new device links. Logging it '
              'out loses that key: you will not be able to link devices and '
              'will need a fresh invite from the admin to rejoin.',
              key: const Key('log-out-identity-warning'),
              style: TextStyle(color: error),
            ),
          ],
        ],
      ),
      actions: [
        TextButton(
          key: const Key('log-out-cancel'),
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('log-out-confirm'),
          style: identityDevice
              ? FilledButton.styleFrom(backgroundColor: error)
              : null,
          onPressed: () => Navigator.of(context).pop(true),
          child: const Text('Log out'),
        ),
      ],
    );
  }
}
