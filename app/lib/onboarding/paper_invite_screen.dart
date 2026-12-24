// app-ui: invite-verified-identity — join from a typed "paper invite". When the
// recipient cannot paste the invite text, the admin reads out four fields: the
// relay address, the user id, the code and a short TLS pin fingerprint. The
// fingerprint pins the server's key with no trust-on-first-use, so a wrong one
// is refused rather than trusted.
import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/shell_app_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// Type a paper invite to join.
class PaperInviteScreen extends StatefulWidget {
  const PaperInviteScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<PaperInviteScreen> createState() => _PaperInviteScreenState();
}

class _PaperInviteScreenState extends State<PaperInviteScreen> {
  final _relay = TextEditingController();
  final _userId = TextEditingController();
  final _code = TextEditingController();
  final _fingerprint = TextEditingController();
  String? _error;
  bool _joining = false;

  @override
  void dispose() {
    _relay.dispose();
    _userId.dispose();
    _code.dispose();
    _fingerprint.dispose();
    super.dispose();
  }

  /// Splits `username@server` into a [UserRef]; null if malformed.
  UserRef? _parseUserId(String text) {
    final at = text.lastIndexOf('@');
    if (at <= 0 || at == text.length - 1) return null;
    return UserRef(
      username: text.substring(0, at),
      serverId: text.substring(at + 1),
    );
  }

  Future<void> _join() async {
    final relay = _relay.text.trim();
    final user = _parseUserId(_userId.text.trim());
    final code = _code.text.trim();
    final fingerprint = _fingerprint.text.trim();
    if (relay.isEmpty || user == null || code.isEmpty || fingerprint.isEmpty) {
      setState(
        () => _error =
            'Fill in all four fields. The user id looks like username@server.',
      );
      return;
    }
    setState(() {
      _joining = true;
      _error = null;
    });
    try {
      await widget.core.registerPaper(relay, user, code, fingerprint);
      // The core turns ready and the shell shows the group.
    } catch (error) {
      if (!mounted) return;
      setState(() {
        _joining = false;
        // A fingerprint mismatch or network error comes back as a network-kind
        // error; say the join did not go through.
        _error = error is CoreError && error.kind == CoreErrorKind.network
            ? 'Could not reach that server, or its fingerprint did not match. '
                  'Check the address and the fingerprint and try again.'
            : 'Could not join. ${errorText(error)}';
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return Scaffold(
      appBar: shellAppBar(widget.core),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Text('Type an invite', style: text.titleLarge),
          const SizedBox(height: 8),
          const Text(
            'Enter the four things the admin read out to you. The fingerprint '
            'must match exactly — it is what proves you are reaching the right '
            'server.',
          ),
          const SizedBox(height: 16),
          TextField(
            key: const Key('paper-relay'),
            controller: _relay,
            autocorrect: false,
            enableSuggestions: false,
            keyboardType: TextInputType.url,
            decoration: const InputDecoration(
              labelText: 'Relay address',
              hintText: 'host:port',
              border: OutlineInputBorder(),
            ),
          ),
          const SizedBox(height: 12),
          TextField(
            key: const Key('paper-user'),
            controller: _userId,
            autocorrect: false,
            enableSuggestions: false,
            textCapitalization: TextCapitalization.none,
            decoration: const InputDecoration(
              labelText: 'User id',
              hintText: 'username@server',
              border: OutlineInputBorder(),
            ),
          ),
          const SizedBox(height: 12),
          TextField(
            key: const Key('paper-code'),
            controller: _code,
            autocorrect: false,
            enableSuggestions: false,
            decoration: const InputDecoration(
              labelText: 'Code',
              border: OutlineInputBorder(),
            ),
          ),
          const SizedBox(height: 12),
          TextField(
            key: const Key('paper-fingerprint'),
            controller: _fingerprint,
            autocorrect: false,
            enableSuggestions: false,
            textCapitalization: TextCapitalization.characters,
            decoration: const InputDecoration(
              labelText: 'Fingerprint',
              hintText: 'ABCD-EFGH-IJKL-MNOP',
              border: OutlineInputBorder(),
            ),
          ),
          const SizedBox(height: 16),
          Align(
            alignment: Alignment.centerRight,
            child: FilledButton(
              key: const Key('paper-join'),
              onPressed: _joining ? null : _join,
              child: Text(_joining ? 'Joining…' : 'Join'),
            ),
          ),
          if (_error case final error?) ...[
            const SizedBox(height: 12),
            Text(
              error,
              style: asTyped(
                context,
                TextStyle(color: Theme.of(context).colorScheme.error),
              ),
            ),
          ],
        ],
      ),
    );
  }
}
