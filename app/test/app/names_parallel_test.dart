// spec: app-shell/chats-list-efficiency
import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:vyajena/app/names.dart';
import 'package:vyajena/core/core_service.dart';

import '../support/app.dart';
import '../support/fake_core_service.dart';

/// A core whose name fetches wait until the test releases them.
class GatedCore extends FakeCoreService {
  final List<String> asked = [];
  final Completer<void> gate = Completer<void>();

  @override
  Future<String> displayName(UserRef user) async {
    asked.add(user.username);
    await gate.future;
    return 'Name of ${user.username}';
  }
}

void main() {
  test('uncached users are fetched together, not one after another', () async {
    final core = GatedCore();
    final names = UserNames(core);
    final load = names.load([alice, bob, akhil, alice]);
    await Future<void>.delayed(Duration.zero);

    // Every distinct user's fetch is in flight before any of them returns.
    expect(core.asked, ['alice', 'bob', 'akhil']);

    core.gate.complete();
    await load;
    expect(names.of(bob), 'Name of bob');
    expect(names.of(akhil), 'Name of akhil');
  });

  test('cached users are not fetched again', () async {
    final core = GatedCore()..gate.complete();
    final names = UserNames(core);
    await names.load([alice]);
    await names.load([alice, bob]);
    expect(core.asked, ['alice', 'bob']);
  });
}
