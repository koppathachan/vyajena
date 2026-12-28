// app-ui: Log out this device (client-runtime: Logout clears local state and
// returns to first-run). The Profile tab's "Log out" action and its client-side
// guard: a linked device confirms and logs out; the admin's identity device is
// blocked and steered to operator recovery; a member's identity device warns
// first.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

final profileTab = find.byKey(const Key('tab-profile'));
final logOutEntry = find.byKey(const Key('settings-log-out'));
final logOutDialog = find.byKey(const Key('log-out-dialog'));
final logOutConfirm = find.byKey(const Key('log-out-confirm'));
final logOutCancel = find.byKey(const Key('log-out-cancel'));
final identityWarning = find.byKey(const Key('log-out-identity-warning'));
final adminBlocked = find.byKey(const Key('log-out-admin-blocked'));

/// Opens the Profile tab for [core], letting the identity-key load settle.
Future<void> openProfile(WidgetTester tester, FakeCoreService core) async {
  tall(tester);
  await openHome(tester, core);
  await tap(tester, profileTab);
}

void main() {
  // spec: app-ui/log-out-this-device
  testWidgets('a linked device confirms and logs out', (tester) async {
    final core = FakeCoreService(storedUser: bob)
      ..admin = false
      ..holdsIdentity = false;
    await openProfile(tester, core);
    await tester.ensureVisible(logOutEntry);

    await tap(tester, logOutEntry);
    // A plain confirm — no identity-loss warning on a linked device.
    expect(logOutDialog, findsOneWidget);
    expect(identityWarning, findsNothing);

    await tap(tester, logOutConfirm);
    expect(core.calls, contains('logout'));
    expect(core.state.value, CoreState.unregistered);
  });

  // spec: app-ui/log-out-this-device
  testWidgets('dismissing the confirmation logs nothing out', (tester) async {
    final core = FakeCoreService(storedUser: bob)
      ..admin = false
      ..holdsIdentity = false;
    await openProfile(tester, core);
    await tap(tester, logOutEntry);
    await tap(tester, logOutCancel);
    expect(core.calls, isNot(contains('logout')));
    expect(core.state.value, CoreState.ready);
  });

  // spec: app-ui/log-out-this-device
  testWidgets('the admin identity device is blocked and steered to recovery', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: akira)
      ..admin = true
      ..holdsIdentity = true;
    await openProfile(tester, core);
    await tester.ensureVisible(logOutEntry);

    await tap(tester, logOutEntry);
    // Blocked: a recovery notice, no confirm, nothing logged out.
    expect(adminBlocked, findsOneWidget);
    expect(logOutDialog, findsNothing);
    // The recovery notice is in the block dialog (the greyed delete tile also
    // mentions admin-reset, so scope the check to the dialog).
    expect(
      find.descendant(
        of: adminBlocked,
        matching: find.textContaining('admin-reset'),
      ),
      findsOneWidget,
    );
    await tap(tester, find.byKey(const Key('log-out-admin-blocked-ok')));
    expect(core.calls, isNot(contains('logout')));
    expect(core.state.value, CoreState.ready);
  });

  // spec: app-ui/log-out-this-device
  testWidgets('the owner identity device with a lobby co-admin warns first', (
    tester,
  ) async {
    final carol = UserRef(username: 'carol', serverId: akira.serverId);
    final core = FakeCoreService(storedUser: akira)
      ..admin = true
      ..holdsIdentity = true;
    core.groupAdminSets[0] = [akira, carol];
    await openProfile(tester, core);
    await tester.ensureVisible(logOutEntry);

    await tap(tester, logOutEntry);
    expect(adminBlocked, findsNothing);
    expect(logOutDialog, findsOneWidget);
    expect(find.byKey(const Key('log-out-owner-warning')), findsOneWidget);
    expect(
      find.descendant(
        of: logOutDialog,
        matching: find.textContaining('admin-reset'),
      ),
      findsOneWidget,
    );

    await tap(tester, logOutConfirm);
    expect(core.calls, contains('logout'));
    expect(core.state.value, CoreState.unregistered);
  });

  // spec: app-ui/log-out-this-device
  testWidgets('a member identity device warns then logs out', (tester) async {
    final core = FakeCoreService(storedUser: bob)
      ..admin = false
      ..holdsIdentity = true;
    await openProfile(tester, core);
    await tester.ensureVisible(logOutEntry);

    await tap(tester, logOutEntry);
    // The blocking warning is shown before the confirm.
    expect(logOutDialog, findsOneWidget);
    expect(identityWarning, findsOneWidget);

    await tap(tester, logOutConfirm);
    expect(core.calls, contains('logout'));
    expect(core.state.value, CoreState.unregistered);
  });

  // spec: app-ui/offline-logout-says-what-is-left
  testWidgets('Logging out on a plane: the confirmation says what stays '
      'listed, and the logout does not wait', (tester) async {
    final core = FakeCoreService(storedUser: alice)..holdsIdentity = false;
    await openProfile(tester, core);
    core.emit(
      const CoreEvent.connection(status: ConnectionStatus.disconnected),
    );
    await settle(tester);
    await tap(tester, logOutEntry);
    expect(
      find.descendant(
        of: logOutDialog,
        matching: find.text(
          'You are offline. This device stays in Your devices until it has a '
          'connection once more, or until you revoke it from another device.',
        ),
      ),
      findsOneWidget,
    );
    await tap(tester, logOutConfirm);
    expect(core.state.value, CoreState.unregistered);
  });

  // spec: app-ui/offline-logout-says-what-is-left
  testWidgets('connected, the confirmation says nothing of it', (tester) async {
    final core = FakeCoreService(storedUser: alice)..holdsIdentity = false;
    await openProfile(tester, core);
    core.emit(const CoreEvent.connection(status: ConnectionStatus.connected));
    await settle(tester);
    await tap(tester, logOutEntry);
    expect(logOutDialog, findsOneWidget);
    expect(find.byKey(const Key('log-out-offline')), findsNothing);
  });
}
