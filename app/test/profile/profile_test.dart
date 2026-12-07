// app-ui: Profile and members.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/profile/profile_screen.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

/// A tall screen: the Pet card at the top pushes the fields down, and the
/// Profile list is lazy.
void tall(WidgetTester tester) {
  tester.view.physicalSize = const Size(800, 2400);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
}

void main() {
  // spec: app-ui/profile-and-members
  testWidgets('Alice renames herself: the core sends a Profile', (
    tester,
  ) async {
    tall(tester);
    final core = FakeCoreService(storedUser: alice);
    await openHome(tester, core);
    await openProfileTab(tester);
    await tester.enterText(find.byKey(const Key('displayName')), 'Ali');
    await tap(tester, find.text('Save'));
    expect(core.calls, contains('setProfile'));
    expect(core.args['setProfile'], (displayName: 'Ali', about: null));
  });

  // spec: app-ui/profile-and-members
  testWidgets('saving the pushed (non-embedded) profile confirms with a '
      'SnackBar, then pops', (tester) async {
    tall(tester);
    final core = FakeCoreService(storedUser: alice);
    await core.open(); // populate core.user, as app startup would
    // The pushed profile screen (Routes.profile / desktop rail), not the
    // embedded Profile tab — the path that used to pop with no confirmation.
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) => Scaffold(
            body: Center(
              child: ElevatedButton(
                onPressed: () => Navigator.of(context).push(
                  MaterialPageRoute<void>(
                    builder: (_) => ProfileScreen(core: core),
                  ),
                ),
                child: const Text('open'),
              ),
            ),
          ),
        ),
      ),
    );
    await tap(tester, find.text('open'));
    await settle(tester);

    await tester.enterText(find.byKey(const Key('displayName')), 'Ali');
    expect(find.text('Profile saved'), findsNothing);

    await tap(tester, find.text('Save'));
    expect(core.calls, contains('setProfile'));
    // A confirmation toast shows, and the screen pops back.
    expect(find.text('Profile saved'), findsOneWidget);
    expect(find.byType(ProfileScreen), findsNothing);
  });

  // spec: app-ui/profile-and-members
  testWidgets('Alice renames herself: everyone sees "Ali (alice)"', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: bob);
    await openApp(tester, core);
    core.receive(alice, 'hi');
    await settle(tester);
    expect(find.text('alice'), findsOneWidget);

    // Alice's Profile reaches Bob's core, which emits ProfileChanged.
    core.displayNames['alice@chat'] = 'Ali (alice)';
    core.emit(const CoreEvent.profileChanged(user: alice, displayName: 'Ali'));
    await settle(tester);
    expect(find.text('Ali (alice)'), findsOneWidget);
  });

  // spec: app-ui/profile-and-members
  testWidgets('the username is shown read-only with the saved profile', (
    tester,
  ) async {
    tall(tester);
    final core = FakeCoreService(storedUser: alice)
      ..profiles = {
        'alice@chat': const ProfileInfo(displayName: 'Ali', about: 'tea'),
      };
    await openHome(tester, core);
    await openProfileTab(tester);
    final username = tester.widget<TextField>(
      find.descendant(
        of: find.byKey(const Key('username')),
        matching: find.byType(TextField),
      ),
    );
    expect(username.controller?.text, 'alice@chat');
    expect(username.readOnly, isTrue);
    expect(username.enabled, isFalse);
    expect(
      tester
          .widget<TextField>(find.byKey(const Key('displayName')))
          .controller
          ?.text,
      'Ali',
    );
    expect(
      tester.widget<TextField>(find.byKey(const Key('about'))).controller?.text,
      'tea',
    );
  });
}
