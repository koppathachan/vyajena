// spec: app-ui/update-nudge
// The pure version-compare rule (version_check.dart): numeric major.minor.patch
// comparison, blocking precedence, and the fail-open rule on bad input.
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/update/version_check.dart';

void main() {
  // spec: app-ui/update-nudge
  test('below the minimum blocks (mustUpdate)', () {
    expect(
      classifyUpdate(running: '1.3.0', latest: '1.6.0', min: '1.4.0'),
      UpdateStatus.mustUpdate,
    );
  });

  // spec: app-ui/update-nudge
  test('between the minimum and the latest nudges (updateAvailable)', () {
    expect(
      classifyUpdate(running: '1.5.0', latest: '1.6.0', min: '1.4.0'),
      UpdateStatus.updateAvailable,
    );
  });

  // spec: app-ui/update-nudge
  test('at or above the latest is silent (none)', () {
    expect(
      classifyUpdate(running: '1.6.0', latest: '1.6.0', min: '1.4.0'),
      UpdateStatus.none,
    );
    expect(
      classifyUpdate(running: '2.0.0', latest: '1.6.0', min: '1.4.0'),
      UpdateStatus.none,
    );
  });

  // spec: app-ui/update-nudge
  test('equal to the minimum is allowed (not blocked)', () {
    // running == min is "up to date" for the minimum; only latest decides.
    expect(
      classifyUpdate(running: '1.4.0', latest: '1.4.0', min: '1.4.0'),
      UpdateStatus.none,
    );
    expect(
      classifyUpdate(running: '1.4.0', latest: '1.6.0', min: '1.4.0'),
      UpdateStatus.updateAvailable,
    );
  });

  // spec: app-ui/update-nudge
  test('blocking takes precedence over the banner', () {
    // Below both: the blocking screen wins, not the banner.
    expect(
      classifyUpdate(running: '1.0.0', latest: '1.6.0', min: '1.4.0'),
      UpdateStatus.mustUpdate,
    );
  });

  // spec: app-ui/update-nudge
  test('build metadata after + is ignored', () {
    // 1.4.0+17 compares as 1.4.0, so it is not below the 1.4.0 minimum.
    expect(
      classifyUpdate(running: '1.4.0+17', latest: '1.4.0', min: '1.4.0'),
      UpdateStatus.none,
    );
    expect(
      classifyUpdate(running: '1.3.9+99', latest: '1.6.0', min: '1.4.0'),
      UpdateStatus.mustUpdate,
    );
  });

  // spec: app-ui/update-nudge
  test('missing components count as zero', () {
    // "1.4" == "1.4.0"; running 1.4 is at the 1.4.0 minimum, below 1.6.
    expect(
      classifyUpdate(running: '1.4', latest: '1.6', min: '1.4.0'),
      UpdateStatus.updateAvailable,
    );
    expect(
      classifyUpdate(running: '2', latest: '1.6.0', min: '1.4.0'),
      UpdateStatus.none,
    );
  });

  // spec: app-ui/update-nudge
  test('an empty advisory value is ignored', () {
    // No minimum set: never blocks, even far below the latest.
    expect(
      classifyUpdate(running: '0.1.0', latest: '1.6.0', min: ''),
      UpdateStatus.updateAvailable,
    );
    // No versions at all: nothing.
    expect(
      classifyUpdate(running: '0.1.0', latest: '', min: ''),
      UpdateStatus.none,
    );
  });

  // spec: app-ui/update-nudge
  test('a non-numeric advisory value is ignored (fail-open)', () {
    // "newest"/"latest" are not dotted-numeric: treated as absent, no block.
    expect(
      classifyUpdate(running: '1.0.0', latest: '1.6.0', min: 'newest'),
      UpdateStatus.updateAvailable,
    );
    expect(
      classifyUpdate(running: '1.0.0', latest: 'latest', min: ''),
      UpdateStatus.none,
    );
    // A malformed component (empty between dots) is not numeric.
    expect(
      classifyUpdate(running: '1.0.0', latest: '1.6.0', min: '1..0'),
      UpdateStatus.updateAvailable,
    );
  });

  // spec: app-ui/update-nudge
  test('an unparseable running version never blocks or nags', () {
    expect(
      classifyUpdate(running: 'dev', latest: '1.6.0', min: '1.4.0'),
      UpdateStatus.none,
    );
    expect(
      classifyUpdate(running: '', latest: '1.6.0', min: '1.4.0'),
      UpdateStatus.none,
    );
  });
}
