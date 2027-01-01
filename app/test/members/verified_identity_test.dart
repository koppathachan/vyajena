// app-ui: invite-verified-identity — the two-tier verified badge on a member,
// the admin's optional shared-secret question and paper invite, the joiner's
// paper-invite entry, and the joiner answering the agreed question.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/core/core_service.dart';
import 'package:vyajena/members/verified_badge.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

final contactsTab = find.byKey(const Key('tab-contacts'));

FakeCoreService group() => FakeCoreService(storedUser: alice)
  ..dms = true
  ..memberDevices = const [
    MemberDevice(user: akira, device: '01'),
    MemberDevice(user: alice, device: '02'),
    MemberDevice(user: bob, device: '03'),
  ]
  ..displayNames = {
    'alice@chat': 'Ali (alice)',
    'bob@chat': 'Bobby (bob)',
    'akira@chat': 'akira',
  };

FakeCoreService adminCore() => FakeCoreService(storedUser: akira)..admin = true;

void main() {
  // spec: invite-verified-identity/clients-verify-a-badge-against-the-admins-pinned-key-and-the-pinned-subject-key
  testWidgets('the badge widget labels each verified tier, and nothing when '
      'unverified', (tester) async {
    for (final (status, label) in const [
      (VerifiedStatus.invite, 'Verified · invite'),
      (VerifiedStatus.challenge, 'Verified · shared secret'),
      (VerifiedStatus.admin, 'Admin'),
      (VerifiedStatus.revoked, 'Verification revoked'),
    ]) {
      await tester.pumpWidget(
        MaterialApp(home: Scaffold(body: VerifiedBadge(status: status))),
      );
      expect(find.text(label), findsOneWidget, reason: '$status');
    }
    await tester.pumpWidget(
      const MaterialApp(
        home: Scaffold(body: VerifiedBadge(status: VerifiedStatus.unverified)),
      ),
    );
    expect(find.byKey(const Key('verified-badge')), findsNothing);
  });

  // spec: invite-verified-identity/clients-verify-a-badge-against-the-admins-pinned-key-and-the-pinned-subject-key
  testWidgets("a member's profile shows their shared-secret badge", (
    tester,
  ) async {
    final core = group()..verifiedStates = {'bob@chat': VerifiedStatus.challenge};
    await openHome(tester, core);
    await tap(tester, contactsTab);
    await tap(tester, find.byKey(const Key('contact-bob')));

    expect(core.calls, contains('refreshAttestations'));
    expect(find.text('Verified · shared secret'), findsOneWidget);
  });

  // spec: invite-verified-identity/admin-mints-an-invite-method-attestation-when-an-invited-user-joins
  testWidgets('admin attaches a shared-secret question and gets a paper invite',
      (tester) async {
    tall(tester);
    final core = await openHome(tester, adminCore());
    await contactsAction(tester, 'contacts-invite');
    await tester.enterText(find.byKey(const Key('username')), 'bob');

    // The challenge fields appear only when the switch is on.
    expect(find.byKey(const Key('challenge-question')), findsNothing);
    await tap(tester, find.byKey(const Key('challenge-toggle')));
    expect(find.byKey(const Key('challenge-question')), findsOneWidget);

    await tester.enterText(
      find.byKey(const Key('challenge-question')),
      'Our agreed phrase?',
    );
    await tester.enterText(
      find.byKey(const Key('challenge-answer')),
      'the maple tree by the old blue house',
    );
    await tap(tester, find.widgetWithText(FilledButton, 'Invite'));

    expect(core.calls, contains('createInviteWithChallenge'));
    final args = core.args['createInviteWithChallenge'] as ({
      String username,
      String question,
      String answer,
    });
    expect(args.username, 'bob');
    expect(args.question, 'Our agreed phrase?');
    // The paper invite (with its fingerprint) is shown to read out.
    expect(find.byKey(const Key('paper-invite')), findsOneWidget);
    expect(find.byKey(const Key('paper-fingerprint')), findsOneWidget);
  });

  // spec: invite-verified-identity/challenge-answer-strength-and-offline-guess-resistance
  testWidgets('a too-short agreed answer is refused before any core call', (
    tester,
  ) async {
    tall(tester);
    final core = await openHome(tester, adminCore());
    await contactsAction(tester, 'contacts-invite');
    await tester.enterText(find.byKey(const Key('username')), 'bob');
    await tap(tester, find.byKey(const Key('challenge-toggle')));
    await tester.enterText(
      find.byKey(const Key('challenge-question')),
      'q?',
    );
    await tester.enterText(find.byKey(const Key('challenge-answer')), 'short');
    await tap(tester, find.widgetWithText(FilledButton, 'Invite'));

    expect(core.calls, isNot(contains('createInviteWithChallenge')));
    expect(find.textContaining('at least'), findsOneWidget);
  });

  // spec: invite-verified-identity/paper-invite-is-typeable-and-preserves-pinned-tls
  testWidgets('a joiner types a paper invite and the core registers from it', (
    tester,
  ) async {
    final core = await openApp(tester);
    expect(find.text('Join with your invite'), findsOneWidget);
    await tap(tester, find.byKey(const Key('type-invite')));

    await tester.enterText(
      find.byKey(const Key('paper-relay')),
      'relay.example:443',
    );
    await tester.enterText(find.byKey(const Key('paper-user')), 'bob@chat');
    await tester.enterText(find.byKey(const Key('paper-code')), 'code-bob');
    await tester.enterText(
      find.byKey(const Key('paper-fingerprint')),
      'ABCD-EFGH-IJKL-MNOP',
    );
    await tap(tester, find.byKey(const Key('paper-join')));

    expect(core.calls, contains('registerPaper'));
    final args = core.args['registerPaper'] as ({
      String relayAddress,
      UserRef user,
      String code,
      String fingerprint,
    });
    expect(args.relayAddress, 'relay.example:443');
    expect(args.user, const UserRef(username: 'bob', serverId: 'chat'));
    expect(args.fingerprint, 'ABCD-EFGH-IJKL-MNOP');
  });

  // spec: invite-verified-identity/challenge-invite-binds-a-shared-secret-answer-to-the-joiners-key
  testWidgets('the joiner answers the agreed question from their profile', (
    tester,
  ) async {
    final core = FakeCoreService(storedUser: bob)
      ..memberDevices = const [
        MemberDevice(user: akira, device: '01'),
        MemberDevice(user: bob, device: '03'),
      ]
      ..challengeQuestionText = 'Our agreed phrase?';
    tall(tester);
    await openHome(tester, core);
    await openProfileTab(tester);

    await tap(tester, find.byKey(const Key('settings-verify-self')));
    expect(find.text('Our agreed phrase?'), findsOneWidget);
    await tester.enterText(
      find.byKey(const Key('challenge-answer-field')),
      'the maple tree by the old blue house',
    );
    await tap(tester, find.byKey(const Key('challenge-submit')));

    expect(core.calls, contains('answerChallenge'));
    expect(core.answeredChallenge, 'the maple tree by the old blue house');
    expect(find.byKey(const Key('challenge-done')), findsOneWidget);
  });
}
