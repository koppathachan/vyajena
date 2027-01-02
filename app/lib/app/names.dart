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
  final Map<String, MemberPetView?> _pet = {};

  static String _key(UserRef user) => '${user.username}@${user.serverId}';

  /// The cached name of [user], or its username until [load] got it.
  String of(UserRef user) => _names[_key(user)] ?? user.username;

  /// The cached short name of [user]: the display name alone, or the
  /// username. What a mention shows after its "@" (mentions design D2).
  String short(UserRef user) => _short[_key(user)] ?? user.username;

  /// The cached `about` of [user] (message-content: User-owned profiles), or
  /// null when they set none (or [load] has not fetched it).
  String? about(UserRef user) => _about[_key(user)];

  /// The cached pet of [user] as other members see it
  /// (activity-pet-visible-to-others), or null when they have none to show.
  MemberPetView? pet(UserRef user) => _pet[_key(user)];

  /// Fetches the names of [users] not cached yet. The uncached users are
  /// fetched concurrently, not one at a time, so a list with many users loads
  /// in one round instead of 2×N serial bridge calls. Each user's fetch is
  /// caught on its own, so one flaky profile fetch leaves only that user
  /// uncached (retried on the next load) instead of discarding every name
  /// fetched this round and throwing out of a fire-and-forget reload.
  Future<void> load(Iterable<UserRef> users) async {
    // The uncached users, de-duplicated by key (keeping the first UserRef).
    final pending = <String, UserRef>{};
    for (final user in users) {
      final key = _key(user);
      if (_names.containsKey(key) || pending.containsKey(key)) continue;
      pending[key] = user;
    }
    if (pending.isEmpty) return;
    final entries = pending.entries.toList();
    final fetched = await Future.wait([
      for (final e in entries)
        () async {
          try {
            return await (
              core.displayName(e.value),
              core.profile(e.value),
            ).wait;
          } on Object {
            // This user's fetch failed: leave it uncached so a later load
            // tries again, without voiding the rest of this batch.
            return null;
          }
        }(),
    ]);
    for (var i = 0; i < entries.length; i++) {
      final result = fetched[i];
      if (result == null) continue;
      final key = entries[i].key;
      final user = entries[i].value;
      final (name, profile) = result;
      _names[key] = name;
      final display = profile.displayName?.trim();
      final about = profile.about?.trim();
      _pet[key] = profile.pet;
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
    _pet.remove(_key(user));
  }
}

/// "Bob", "Bob and Carol", "Bob, Carol and Dan".
String joinNames(List<String> names) => names.length < 2
    ? names.join()
    : '${names.take(names.length - 1).join(', ')} and ${names.last}';
