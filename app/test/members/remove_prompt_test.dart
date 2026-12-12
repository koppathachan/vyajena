// app-ui: roster-of-record remove prompt (change `roster-of-record`).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/members/remove_prompt.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

Future<FakeCoreService> pumpHost(WidgetTester tester) async {
  final core = FakeCoreService(storedUser: alice)
    ..displayNames = {'bob@chat': 'Bob'};
  await tester.pumpWidget(
    MaterialApp(
      home: RemovePromptHost(
        core: core,
        child: const Scaffold(body: SizedBox.expand()),
      ),
    ),
  );
  return core;
}

void raise(FakeCoreService core, {int chatId = 0, String device = 'ab12'}) {
  core.emit(CoreEvent.removePrompt(chatId: chatId, user: bob, device: device));
}

void main() {
  // spec: group-roster/reconciler-surfaces-drift
  testWidgets('a remove prompt shows a confirm dialog and nothing changes '
      'until Remove is tapped', (tester) async {
    final core = await pumpHost(tester);
    raise(core);
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('remove-prompt')), findsOneWidget);
    expect(find.text('Remove Bob?'), findsOneWidget);
    expect(core.calls, isEmpty);

    await tester.tap(find.byKey(const Key('remove-prompt-confirm')));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('remove-prompt')), findsNothing);
    expect(core.calls, contains('removeFromGroup'));
    expect(core.args['removeFromGroup'], [0, bob]);
    expect(find.textContaining('Removing Bob'), findsOneWidget);
  });

  // spec: group-roster/reconciler-surfaces-drift
  testWidgets('dismissing a remove prompt changes nothing', (tester) async {
    final core = await pumpHost(tester);
    raise(core);
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('remove-prompt-dismiss')));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('remove-prompt')), findsNothing);
    expect(core.calls, isEmpty);
  });

  // spec: group-roster/reconciler-surfaces-drift
  testWidgets('a repeat prompt for the same device is collapsed while one is '
      'open', (tester) async {
    final core = await pumpHost(tester);
    raise(core);
    raise(core);
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('remove-prompt')), findsOneWidget);
    await tester.tap(find.byKey(const Key('remove-prompt-dismiss')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('remove-prompt')), findsNothing);
  });

  // spec: group-roster/reconciler-surfaces-drift
  testWidgets('a failed remove shows the error', (tester) async {
    final core = await pumpHost(tester);
    core.fails['removeFromGroup'] = const CoreError(
      kind: CoreErrorKind.internal,
      message: 'nope',
    );
    raise(core);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('remove-prompt-confirm')));
    await tester.pumpAndSettle();

    expect(find.textContaining('nope'), findsOneWidget);
  });
}
