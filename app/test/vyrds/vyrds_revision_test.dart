// vyrds-games: The Vyrds crates and the game widget come from one revision.
// Reads `pubspec.yaml` and the workspace `Cargo.toml` as text.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

const vyrdsRepository = 'github.com/koppathachan/vyrds';

/// The fields of the `vyrds_ui` git dependency in `pubspec.yaml`.
Map<String, String> widgetSource() {
  final lines = File('pubspec.yaml').readAsLinesSync();
  final start = lines.indexWhere((line) => line.trimRight() == '  vyrds_ui:');
  expect(start, isNot(-1), reason: 'pubspec.yaml names vyrds_ui');
  final fields = <String, String>{};
  for (final line in lines.skip(start + 1)) {
    if (!line.startsWith('    ')) break;
    final field = RegExp(r'^\s+([a-z]+): (\S+)\s*$').firstMatch(line);
    if (field != null) fields[field.group(1)!] = field.group(2)!;
  }
  return fields;
}

/// The revision each Vyrds crate of the workspace is taken from.
Set<String> crateRevisions() => {
  for (final line in File('../Cargo.toml').readAsLinesSync())
    if (line.startsWith('vyrds-'))
      RegExp(r'(?:rev|tag) = "([^"]+)"').firstMatch(line)!.group(1)!,
};

void main() {
  // spec: vyrds-games/the-vyrds-crates-and-the-game-widget-come-from-one-revision
  test('vyrds_ui comes from the revision of the Vyrds crates', () {
    final widget = widgetSource();
    expect(widget['url'], contains(vyrdsRepository));
    expect(widget['path'], 'flutter/vyrds_ui');
    final crates = crateRevisions();
    expect(crates, hasLength(1), reason: 'the Vyrds crates share one revision');
    expect(widget['ref'], crates.single);
  });
}
