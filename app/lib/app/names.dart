// How users are shown: "Ali (alice)", or the username alone, from the
// core's `displayName`, cached until their profile changes.
import '../core/core_service.dart';

/// Display names by user, fetched from the core.
class UserNames {
  UserNames(this.core);

  final CoreService core;
  final Map<String, String> _names = {};
  final Map<String, String> _short = {};
  final Map<String, String?> _about = {};

  static String _key(UserRef user) => '${user.username}@${user.serverId}';

  /// The cached name of [user], or its username until [load] got it.
  String of(UserRef user) => _names[_key(user)] ?? user.username;

  /// The cached short name of [user]: the display name alone, or the
  /// username. What a mention shows after its "@" (mentions design D2).
  String short(UserRef user) => _short[_key(user)] ?? user.username;

  /// The cached `about` of [user] (message-content: User-owned profiles), or
  /// null when they set none (or [load] has not fetched it).
  String? about(UserRef user) => _about[_key(user)];

  /// Fetches the names of [users] not cached yet.
  Future<void> load(Iterable<UserRef> users) async {
    for (final user in users) {
      final key = _key(user);
      if (_names.containsKey(key)) continue;
      _names[key] = await core.displayName(user);
      final profile = await core.profile(user);
      final display = profile.displayName?.trim();
      final about = profile.about?.trim();
      _about[key] = about == null || about.isEmpty ? null : about;
      _short[key] = display == null || display.isEmpty
          ? user.username
          : display;
    }
  }

  /// [user]'s profile changed: fetch the name again next time.
  void forget(UserRef user) {
    _names.remove(_key(user));
    _short.remove(_key(user));
    _about.remove(_key(user));
  }
}
