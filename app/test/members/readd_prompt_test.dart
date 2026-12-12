// app-ui: Manual re-add prompt.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/members/readd_prompt.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

Future<FakeCoreService> pumpHost(WidgetTester tester) async {
  final core = FakeCoreService(storedUser: alice)
    ..displayNames = {'bob@chat': 'Bob'};
  await tester.pumpWidget(
    MaterialApp(
      home: ReaddPromptHost(
        core: core,
        child: const Scaffold(body: SizedBox.expand()),
      ),
    ),
  );
  return core;
}

void raise(FakeCoreService core, {int chatId = 0, String device = 'ab12'}) {
  core.emit(
    CoreEvent.readdPrompt(chatId: chatId, user: bob, device: device),
  );
}

void main() {
  // spec: group-membership/manual-re-add-by-explicit-action
  testWidgets('a re-add prompt shows a confirm dialog and nothing commits '
      'until Re-add is tapped', (tester) async {
    final core = await pumpHost(tester);
    raise(core);
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('readd-prompt')), findsOneWidget);
    expect(find.text('Re-add Bob?'), findsOneWidget);
    expect(core.calls, isEmpty);

    await tester.tap(find.byKey(const Key('readd-prompt-confirm')));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('readd-prompt')), findsNothing);
    expect(core.calls, contains('confirmReadd chat=0 device=ab12'));
    expect(find.textContaining('Re-adding Bob'), findsOneWidget);
  });

  // spec: group-membership/manual-re-add-by-explicit-action
  testWidgets('dismissing a re-add prompt commits nothing', (tester) async {
    final core = await pumpHost(tester);
    raise(core);
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('readd-prompt-dismiss')));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('readd-prompt')), findsNothing);
    expect(core.calls, isEmpty);
  });

  // spec: group-membership/manual-re-add-by-explicit-action
  testWidgets('a repeat prompt for the same device is collapsed while one is '
      'open', (tester) async {
    final core = await pumpHost(tester);
    raise(core);
    raise(core);
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('readd-prompt')), findsOneWidget);
    await tester.tap(find.byKey(const Key('readd-prompt-dismiss')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('readd-prompt')), findsNothing);
  });

  // spec: group-membership/manual-re-add-by-explicit-action
  testWidgets('a failed re-add shows the error', (tester) async {
    final core = await pumpHost(tester);
    core.confirmReaddError = const CoreError(
      kind: CoreErrorKind.internal,
      message: 'nope',
    );
    raise(core);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('readd-prompt-confirm')));
    await tester.pumpAndSettle();

    expect(find.textContaining('nope'), findsOneWidget);
  });
}
