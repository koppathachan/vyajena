// app-ui: Admin screens. Invite a user by username; show the invite text
// to share. Once they join, the admin's device adds them on its own
// (group-membership: Automatic add of new users).
import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/page_bar.dart';
import '../app/shell_app_bar.dart';
import '../app/text_box.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// How long until an invite expires, for display (app-ui: Invite expiry is
/// surfaced). An invite is valid for `invite_ttl` (7 days by default).
String inviteExpiryText(int expiresAtMs, {DateTime? now}) {
  final current = now ?? DateTime.now();
  final remaining = DateTime.fromMillisecondsSinceEpoch(
    expiresAtMs,
  ).difference(current);
  if (!remaining.isNegative && remaining.inDays >= 1) {
    final days = remaining.inDays;
    return 'Expires in ${days == 1 ? '1 day' : '$days days'}.';
  }
  if (!remaining.isNegative && remaining.inHours >= 1) {
    final hours = remaining.inHours;
    return 'Expires in ${hours == 1 ? '1 hour' : '$hours hours'}.';
  }
  if (!remaining.isNegative) {
    final minutes = remaining.inMinutes < 1 ? 1 : remaining.inMinutes;
    return 'Expires in ${minutes == 1 ? '1 minute' : '$minutes minutes'}.';
  }
  return 'This invite has expired — create a new one.';
}

/// Create an invite.
class InviteScreen extends StatefulWidget {
  const InviteScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<InviteScreen> createState() => _InviteScreenState();
}

class _InviteScreenState extends State<InviteScreen> {
  final _username = TextEditingController();
  final _question = TextEditingController();
  final _answer = TextEditingController();
  InviteInfo? _invite;
  PaperInvite? _paper;
  String? _error;
  bool _busy = false;

  /// Whether to attach a shared-secret challenge to the invite
  /// (invite-verified-identity: the joiner proves a secret for the stronger
  /// badge).
  bool _challenge = false;

  /// The minimum challenge-answer length the core enforces
  /// (`MIN_CHALLENGE_ANSWER_CHARS`), mirrored here for a live hint.
  static const _minAnswerChars = 24;

  /// Whether the invite just shown was an existing unused one for this
  /// username, not a freshly minted one (the server keeps at most one pending
  /// invite per username). Drives the "already existed" note.
  bool _existed = false;

  /// Whether another phone holds the open invite for this username.
  bool _elsewhere = false;

  @override
  void dispose() {
    _username.dispose();
    _question.dispose();
    _answer.dispose();
    super.dispose();
  }

  Future<void> _create() async {
    final username = _username.text.trim();
    if (username.isEmpty) return;
    final question = _question.text.trim();
    final answer = _answer.text.trim();
    if (_challenge) {
      if (question.isEmpty || answer.isEmpty) {
        setState(() => _error = 'Enter both a question and the agreed answer.');
        return;
      }
      if (answer.length < _minAnswerChars) {
        setState(
          () => _error =
              'The agreed answer must be at least $_minAnswerChars characters, '
              'with a mix of words — long enough to be hard to guess.',
        );
        return;
      }
    }
    setState(() {
      _busy = true;
      _error = null;
      _invite = null;
      _paper = null;
      _existed = false;
      _elsewhere = false;
    });
    try {
      // The server returns the existing unused invite for a username instead of
      // minting a duplicate; check first so the admin is told when that is what
      // they got, rather than it happening silently.
      final existing = await _hasUnusedInvite(username);
      final invite = _challenge
          ? await widget.core.createInviteWithChallenge(
              username,
              question,
              answer,
            )
          : await widget.core.createInvite(username);
      // The typeable paper form of the same invite, to share out of band.
      PaperInvite? paper;
      try {
        paper = await widget.core.paperInvite(invite.code, invite.user);
      } catch (_) {
        // Keep the normal invite text even if the paper fields are unavailable.
      }
      if (mounted) {
        setState(() {
          _invite = invite;
          _paper = paper;
          _existed = existing;
        });
      }
    } catch (error) {
      if (mounted) {
        setState(() {
          _elsewhere =
              error is CoreError &&
              error.kind == CoreErrorKind.inviteOnAnotherDevice;
          _error = error is CoreError && error.kind == CoreErrorKind.refused
              ? '$username could not be invited right now. Try again, or '
                    'check that the username is right.'
              : errorText(error);
        });
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  /// invite-proof: Invites are authorized by an admin's device. Another phone
  /// made the open invite: a new one takes its place.
  Future<void> _replace() async {
    final username = _username.text.trim();
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final invite = await widget.core.replaceInvite(username);
      final paper = await widget.core.paperInvite(invite.code, invite.user);
      if (mounted) {
        setState(() {
          _invite = invite;
          _paper = paper;
          _elsewhere = false;
        });
      }
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  /// Whether an unused invite for [username] already exists (best-effort; the
  /// server dedupes regardless).
  Future<bool> _hasUnusedInvite(String username) async {
    try {
      final invites = await widget.core.listInvites();
      return invites.any((i) => i.user.username == username);
    } on Object {
      return false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final invite = _invite;
    final text = invite?.text;
    return Scaffold(
      appBar: pageBar(title: const Text('Invite a user')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Card.outlined(
            key: const Key('recovery-note'),
            child: const Padding(
              padding: EdgeInsets.all(12),
              child: Text(
                'Lost a phone or stuck out of sync? Invite the same username '
                'again: they get a new device key and lose the history on '
                'that device. You then see a "safety number changed" prompt: '
                'tap Re-trust to let them back in.',
              ),
            ),
          ),
          const SizedBox(height: 12),
          TextField(
            key: const Key('username'),
            controller: _username,
            autocorrect: false,
            decoration: const InputDecoration(
              labelText: 'Username',
              helperText: 'Their id will be username@server.',
              border: OutlineInputBorder(),
            ),
            onSubmitted: (_) => _create(),
          ),
          const SizedBox(height: 4),
          SwitchListTile(
            key: const Key('challenge-toggle'),
            contentPadding: EdgeInsets.zero,
            value: _challenge,
            onChanged: _busy ? null : (on) => setState(() => _challenge = on),
            title: const Text('Add a shared-secret question'),
            subtitle: const Text(
              'They answer a secret only the two of you know. When you confirm '
              'their answer, they get the stronger "shared secret" badge. The '
              'answer never leaves your devices.',
            ),
          ),
          if (_challenge) ...[
            const SizedBox(height: 8),
            TextField(
              key: const Key('challenge-question'),
              controller: _question,
              decoration: const InputDecoration(
                labelText: 'Question (a reminder they will see)',
                border: OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 8),
            TextField(
              key: const Key('challenge-answer'),
              controller: _answer,
              autocorrect: false,
              enableSuggestions: false,
              decoration: InputDecoration(
                labelText: 'Agreed answer',
                helperText:
                    'At least $_minAnswerChars characters; exact wording and '
                    'case must match what they type.',
                border: const OutlineInputBorder(),
              ),
            ),
          ],
          const SizedBox(height: 12),
          Align(
            alignment: Alignment.centerRight,
            child: FilledButton(
              onPressed: _busy ? null : _create,
              child: const Text('Invite'),
            ),
          ),
          if (_error case final error?)
            Text(
              error,
              style: asTyped(
                context,
                TextStyle(color: Theme.of(context).colorScheme.error),
              ),
            ),
          if (_elsewhere)
            Align(
              alignment: Alignment.centerRight,
              child: OutlinedButton(
                key: const Key('invite-replace'),
                onPressed: _busy ? null : _replace,
                child: const Text('Replace the invite'),
              ),
            ),
          if (invite != null && text != null) ...[
            const SizedBox(height: 16),
            if (_existed) ...[
              Card.outlined(
                key: const Key('invite-existed'),
                child: ListTile(
                  leading: const Icon(Icons.info_outline),
                  title: Text(
                    '${userText(invite.user)} already had an unused invite — '
                    'this is that same one. Revoke it in Invites first if you '
                    'want a fresh one.',
                    style: asTyped(context),
                  ),
                ),
              ),
              const SizedBox(height: 12),
            ],
            Text(
              'Send this invite to ${userText(invite.user)}. It works once. '
              'When they join, a phone in the group lets them in.',
              style: asTyped(context),
            ),
            const SizedBox(height: 8),
            ShareableText(text: text),
            const SizedBox(height: 8),
            Text(
              inviteExpiryText(invite.expiresAtMs),
              key: const Key('invite-expiry'),
              style: Theme.of(context).textTheme.bodySmall,
            ),
            if (_paper case final paper?) ...[
              const SizedBox(height: 16),
              _PaperInviteCard(paper: paper),
            ],
          ],
        ],
      ),
    );
  }
}

/// The typeable "paper invite" form of an invite, for when the recipient cannot
/// receive the invite text (invite-verified-identity: a paper invite is
/// typeable and preserves pinned TLS). The short fingerprint pins the server's
/// TLS key with no trust-on-first-use, so it must be read across accurately.
class _PaperInviteCard extends StatelessWidget {
  const _PaperInviteCard({required this.paper});

  final PaperInvite paper;

  @override
  Widget build(BuildContext context) {
    final mono = asTyped(context, Theme.of(context).textTheme.bodyMedium);
    Widget row(String label, String value, {Key? key}) => Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(label, style: Theme.of(context).textTheme.labelSmall),
          SelectableText(value, key: key, style: mono),
        ],
      ),
    );
    return Card.outlined(
      key: const Key('paper-invite'),
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              'Or read these out to type by hand',
              style: Theme.of(context).textTheme.titleSmall,
            ),
            const SizedBox(height: 4),
            Text(
              'Use this if they cannot paste the invite. Read the fingerprint '
              'across carefully — it proves the server and the admin, and there '
              'is no fallback.',
              style: Theme.of(context).textTheme.bodySmall,
            ),
            const SizedBox(height: 8),
            row('Relay address', paper.relayAddress),
            row('User id', userText(paper.user)),
            row('Code', paper.code),
            row(
              'Fingerprint',
              paper.fingerprint,
              key: const Key('paper-fingerprint'),
            ),
          ],
        ),
      ),
    );
  }
}
