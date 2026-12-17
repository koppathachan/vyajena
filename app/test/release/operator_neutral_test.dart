// app-ui: Published build is operator-neutral in the UI, and client-runtime:
// Published build is operator-agnostic (change `self-hostable`). The app's own
// code bakes in no server, and onboarding names none until an invite does.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/app.dart';

final _literal = RegExp(
  r'"(?:[^"\\\n]|\\.)*"'
  "|"
  r"'(?:[^'\\\n]|\\.)*'",
);
final _ipv4 = RegExp(r'\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b');
final _hostPort = RegExp(
  r'\b(?:localhost|[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}):\d{2,5}\b',
);
final _hex64 = RegExp(r'[0-9a-fA-F]{64}');
final _b64 = RegExp(r'[A-Za-z0-9_-]{43,}');
final _serverId = RegExp(r'''serverId\s*:\s*['"]''');

/// Why [literal] looks like baked server identity, or null.
String? baked(String literal) {
  if (_ipv4.hasMatch(literal)) return 'an IP address';
  if (_hostPort.hasMatch(literal)) return 'a host:port address';
  if (_hex64.hasMatch(literal)) return 'a 32-byte hex pin';
  for (final m in _b64.allMatches(literal)) {
    final lower = RegExp('[a-z]').allMatches(m.group(0)!).length;
    if (lower >= 8) return 'a base64url pin or invite payload';
  }
  return null;
}

void main() {
  // spec: client-runtime/published-build-is-operator-agnostic
  test('the app code embeds no server identity', () {
    final found = <String>[];
    final files = Directory('lib')
        .listSync(recursive: true)
        .whereType<File>()
        .where((f) => f.path.endsWith('.dart'))
        .where((f) => !f.path.startsWith('lib/src/rust/'));
    for (final file in files) {
      final lines = file.readAsLinesSync();
      for (var i = 0; i < lines.length; i++) {
        final line = lines[i];
        if (line.trimLeft().startsWith('//')) continue;
        final at = '${file.path}:${i + 1}';
        if (_serverId.hasMatch(line)) found.add('$at: a serverId constant');
        for (final m in _literal.allMatches(line)) {
          final why = baked(m.group(0)!);
          if (why != null) found.add('$at: $why');
        }
      }
    }
    expect(found, isEmpty, reason: 'baked server identity');
  });

  // spec: client-runtime/published-build-is-operator-agnostic
  test('the guard catches each kind of baked server', () {
    expect(baked("'10.0.0.7:8443'"), 'an IP address');
    expect(baked("'relay.example.org:443'"), 'a host:port address');
    expect(baked("'${'ab' * 32}'"), 'a 32-byte hex pin');
    expect(
      baked("'Cg8xMjcuMC4wLjE6NTAwMjASIHv1IbaMdQ7RLRDsDXbdCjpbFY2nkSkP'"),
      'a base64url pin or invite payload',
    );
    expect(
      _serverId.hasMatch("UserRef(username: 'a', serverId: 'chat')"),
      isTrue,
    );
    expect(baked("'assets/sounds/send.wav'"), isNull);
  });

  // spec: app-ui/published-build-is-operator-neutral-in-the-ui
  testWidgets('onboarding names no server until an invite does', (
    tester,
  ) async {
    await openApp(tester);
    expect(find.text('Join with your invite'), findsOneWidget);
    expect(find.byKey(const Key('invite')), findsOneWidget);
    final texts = tester
        .widgetList<Text>(find.byType(Text))
        .map((t) => t.data ?? t.textSpan?.toPlainText() ?? '');
    for (final text in texts) {
      expect(baked(text), isNull, reason: text);
      expect(text, isNot(contains('@')), reason: text);
      expect(text.toLowerCase(), isNot(contains('lobby')), reason: text);
    }
  });
}
