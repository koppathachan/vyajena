// app-ui: invite-verified-identity — the joiner answers the agreed shared
// secret. The admin set a question on the invite; the joiner types the answer
// they agreed out of band. The answer never leaves this device as text: the
// core binds it to this device's identity key and uploads only a proof, which
// the admin checks against the answer it holds before granting the stronger
// badge.
import 'package:flutter/material.dart';

import '../app/errors.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// Exact-wording minimum for the answer, mirroring the core
/// (`MIN_CHALLENGE_ANSWER_CHARS`).
const _minAnswerChars = 24;

/// Answer the admin's agreed question to earn the shared-secret badge.
class ChallengeAnswerScreen extends StatefulWidget {
  const ChallengeAnswerScreen({super.key, required this.core});

  final CoreService core;

  @override
  State<ChallengeAnswerScreen> createState() => _ChallengeAnswerScreenState();
}

class _ChallengeAnswerScreenState extends State<ChallengeAnswerScreen> {
  final _answer = TextEditingController();
  String? _question;
  bool _loaded = false;
  bool _busy = false;
  String? _error;
  bool _done = false;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _answer.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final question = await widget.core.challengeQuestion();
      if (mounted) {
        setState(() {
          _question = question;
          _loaded = true;
        });
      }
    } catch (error) {
      if (mounted) {
        setState(() {
          _loaded = true;
          _error = errorText(error);
        });
      }
    }
  }

  Future<void> _submit() async {
    final answer = _answer.text.trim();
    if (answer.length < _minAnswerChars) {
      setState(
        () => _error =
            'The answer must be at least $_minAnswerChars characters and match '
            'what you agreed, exactly — same words, same capitals.',
      );
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.core.answerChallenge(answer);
      if (mounted) setState(() => _done = true);
    } catch (error) {
      if (mounted) {
        setState(() {
          _busy = false;
          _error = errorText(error);
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return Scaffold(
      appBar: pageBar(title: const Text('Verify yourself')),
      body: !_loaded
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              padding: const EdgeInsets.all(16),
              children: [
                if (_question == null)
                  Text(
                    key: const Key('no-challenge'),
                    'There is no shared-secret question on your invite.',
                    style: text.bodyLarge?.copyWith(
                      fontFamily: text.bodyMedium?.fontFamily,
                    ),
                  )
                else if (_done)
                  Card.outlined(
                    key: const Key('challenge-done'),
                    child: const ListTile(
                      leading: Icon(Icons.verified_outlined),
                      title: Text('Answer sent'),
                      subtitle: Text(
                        'The admin will confirm it. Once they do, you get the '
                        'shared-secret badge.',
                      ),
                    ),
                  )
                else ...[
                  Text('The admin asked:', style: text.labelLarge),
                  const SizedBox(height: 4),
                  Text(
                    _question!,
                    key: const Key('challenge-question-text'),
                    style: asTyped(context, text.titleMedium),
                  ),
                  const SizedBox(height: 16),
                  TextField(
                    key: const Key('challenge-answer-field'),
                    controller: _answer,
                    autocorrect: false,
                    enableSuggestions: false,
                    minLines: 1,
                    maxLines: 3,
                    decoration: InputDecoration(
                      labelText: 'Your answer',
                      helperText:
                          'At least $_minAnswerChars characters; exact wording '
                          'and capitals must match what you agreed.',
                      border: const OutlineInputBorder(),
                    ),
                  ),
                  const SizedBox(height: 16),
                  Align(
                    alignment: Alignment.centerRight,
                    child: FilledButton(
                      key: const Key('challenge-submit'),
                      onPressed: _busy ? null : _submit,
                      child: Text(_busy ? 'Sending…' : 'Send answer'),
                    ),
                  ),
                ],
                if (_error case final error?) ...[
                  const SizedBox(height: 12),
                  Text(
                    error,
                    style: asTyped(context, TextStyle(color: Theme.of(context).colorScheme.error)),
                  ),
                ],
              ],
            ),
    );
  }
}
