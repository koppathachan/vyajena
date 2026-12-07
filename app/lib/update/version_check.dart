// app-ui: Update nudge. The pure version-compare rule (change `update-nudge`):
// classify the running app version against the server's advertised latest and
// minimum app versions into one of three states. No Flutter, no I/O, no store
// link — just the numeric comparison and the fail-open rule, so it is covered
// by plain unit tests.

/// What the app does about the running version, given the server's advisory.
/// The blocking state takes precedence over the banner.
enum UpdateStatus {
  /// Up to date (or no parseable advisory): show nothing.
  none,

  /// Below the advertised latest (but at or above the minimum): show a soft,
  /// dismissible "update available" banner.
  updateAvailable,

  /// Below the advertised minimum: show a blocking "please update" screen and
  /// do not proceed to connect on that server.
  mustUpdate,
}

/// Classifies [running] against the advertised [latest] and [min] versions.
///
/// Versions are compared as `major.minor.patch` integers: the string is split
/// on `.`, build metadata after a `+` is ignored, a missing component is 0, and
/// every component must be all ASCII digits. An empty or non-numeric [latest]
/// or [min] is treated as absent (that advisory is ignored), and an
/// unparseable [running] version never blocks or nags — a fail-open rule, so a
/// bad parse can never lock a user out. Equality is "up to date":
/// `running == min` is allowed and `running == latest` shows no banner.
///
/// Blocking takes precedence: if [running] is below both, the result is
/// [UpdateStatus.mustUpdate].
UpdateStatus classifyUpdate({
  required String running,
  required String latest,
  required String min,
}) {
  final runningParts = _parseVersion(running);
  // Fail-open: an unparseable running version never blocks or nags.
  if (runningParts == null) return UpdateStatus.none;

  final minParts = _parseVersion(min);
  if (minParts != null && _compare(runningParts, minParts) < 0) {
    return UpdateStatus.mustUpdate;
  }

  final latestParts = _parseVersion(latest);
  if (latestParts != null && _compare(runningParts, latestParts) < 0) {
    return UpdateStatus.updateAvailable;
  }

  return UpdateStatus.none;
}

/// Parses a dotted numeric version into its components, or null when it is
/// empty or not a dotted sequence of decimal numbers. Build metadata after the
/// first `+` is dropped first (e.g. `1.9.0+17` -> `1.9.0`).
List<int>? _parseVersion(String value) {
  final plus = value.indexOf('+');
  final core = plus == -1 ? value : value.substring(0, plus);
  if (core.isEmpty) return null;
  final parts = <int>[];
  for (final component in core.split('.')) {
    if (component.isEmpty) return null;
    final n = int.tryParse(component);
    // int.tryParse accepts a leading sign and whitespace; require plain digits.
    if (n == null || n < 0 || !_allDigits(component)) return null;
    parts.add(n);
  }
  return parts;
}

bool _allDigits(String s) {
  for (final unit in s.codeUnits) {
    if (unit < 0x30 || unit > 0x39) return false;
  }
  return true;
}

/// Compares two versions component-by-component, padding the shorter with
/// zeros. Returns <0, 0 or >0 like [Comparable.compareTo].
int _compare(List<int> a, List<int> b) {
  final length = a.length > b.length ? a.length : b.length;
  for (var i = 0; i < length; i++) {
    final ai = i < a.length ? a[i] : 0;
    final bi = i < b.length ? b[i] : 0;
    if (ai != bi) return ai < bi ? -1 : 1;
  }
  return 0;
}
