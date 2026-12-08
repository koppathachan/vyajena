// app-shell: Member profile (change `contact-about-visibility`). The member
// profile shows the contact's about/status line when they have set one, and
// nothing in its place when they have not.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

const carol = UserRef(username: 'carol', serverId: 'chat');

final contactsTab = find.byKey(const Key('tab-contacts'));
final about = find.byKey(const Key('member-about'));

FakeCoreService group() => FakeCoreService(storedUser: alice)
  ..dms = true
  ..memberDevices = const [
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
    MemberDevice(user: carol, device: '04'),
  ]
  ..displayNames = {
    'alice@chat': 'Ali (alice)',
    'bob@chat': 'Bobby (bob)',
    'carol@chat': 'carol',
  }
  // Bob set an about; Carol set none.
  ..profiles = {
    'alice@chat': const ProfileInfo(displayName: 'Ali'),
    'bob@chat': const ProfileInfo(displayName: 'Bobby', about: 'coffee and code'),
    'carol@chat': const ProfileInfo(),
  };

void main() {
  // spec: app-shell/member-profile
  testWidgets("a member's profile shows their about", (tester) async {
    final core = group();
    await openHome(tester, core);
    await tap(tester, contactsTab);
    await tap(tester, find.byKey(const Key('contact-bob')));

    expect(about, findsOneWidget);
    expect(find.text('coffee and code'), findsOneWidget);
  });

  // spec: app-shell/member-profile
  testWidgets('a member with no about shows no status line', (tester) async {
    final core = group();
    await openHome(tester, core);
    await tap(tester, contactsTab);
    await tap(tester, find.byKey(const Key('contact-carol')));

    expect(about, findsNothing);
  });
}
