// invite-proof: Safety numbers can be compared. A person's safety number, shown
// as numbered groups to read out, and the screen that compares one with what the
// other person's phone shows.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../app/errors.dart';
import '../app/page_bar.dart';
import '../app/theme.dart';
import '../core/core_service.dart';

/// What the number is for, on both profiles.
const safetyNumberHelp =
    'This number belongs to one person. If their phone shows the same one, '
    'nobody is pretending to be them.';

/// What to do before typing.
String compareHelp(String name) =>
    'Meet or call $name. Ask them to open Profile, then Safety number (before '
    'they are in the group, the button is on their waiting screen), and to read '
    'out the groups below. Do not take the number from a message.';

/// The number typed is not that of the key the server named.
String noMatchText(String name) =>
    "This is not $name's number, so nothing was changed. Check that you typed "
    "what their phone shows. If it still does not match, it is not $name's "
    'phone.';

/// Every group asked for wrongly too often.
const wholeNumberText = 'Too many wrong entries. Type the whole number.';

/// The row that opens [user]'s number. For another member it can also be
/// compared.
class SafetyNumberTile extends StatelessWidget {
  const SafetyNumberTile({
    super.key,
    required this.core,
    required this.user,
    this.name,
  });

  final CoreService core;
  final UserRef user;

  /// The other member's name; `null` for this device's user.
  final String? name;

  @override
  Widget build(BuildContext context) => ListTile(
    key: const Key('safety-number'),
    contentPadding: EdgeInsets.zero,
    leading: const Icon(Icons.fingerprint),
    title: const Text('Safety number'),
    subtitle: const Text('Compare it to be sure who you talk to'),
    trailing: const Icon(Icons.chevron_right),
    onTap: () => Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => SafetyNumberScreen(core: core, user: user, name: name),
      ),
    ),
  );
}

/// [SafetyNumberTile]'s screen.
class SafetyNumberScreen extends StatefulWidget {
  const SafetyNumberScreen({
    super.key,
    required this.core,
    required this.user,
    this.name,
  });

  final CoreService core;
  final UserRef user;
  final String? name;

  @override
  State<SafetyNumberScreen> createState() => _SafetyNumberScreenState();
}

class _SafetyNumberScreenState extends State<SafetyNumberScreen> {
  List<String>? _groups;
  bool _loaded = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final groups = await widget.core.safetyNumber(widget.user);
      if (mounted) setState(() => _groups = groups);
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _loaded = true);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final groups = _groups;
    return Scaffold(
      appBar: pageBar(title: const Text('Safety number')),
      body: ListView(
        padding: const EdgeInsets.all(24),
        children: [
          const Text(safetyNumberHelp),
          const SizedBox(height: 24),
          if (_error case final error?)
            Text(
              error,
              style: asTyped(
                context,
                TextStyle(color: theme.colorScheme.error),
              ),
            )
          else if (_loaded && groups == null)
            const Text('This phone does not know their number yet.'),
          if (groups != null)
            Wrap(
              key: const Key('safety-number-groups'),
              spacing: 20,
              runSpacing: 16,
              children: [
                for (final (i, group) in groups.indexed)
                  Semantics(
                    label: 'Group ${i + 1}: ${group.split('').join(' ')}',
                    excludeSemantics: true,
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text('${i + 1}', style: theme.textTheme.labelSmall),
                        Text(
                          group,
                          style: asTyped(context, theme.textTheme.titleLarge),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
          if (widget.name case final name? when groups != null) ...[
            const SizedBox(height: 32),
            FilledButton(
              key: const Key('safety-number-compare'),
              onPressed: () async {
                final same = await compareSafetyNumber(
                  context,
                  widget.core,
                  widget.user,
                  name,
                );
                if (same && context.mounted) Navigator.of(context).pop();
              },
              child: Text('Compare with $name', style: asTyped(context)),
            ),
          ],
        ],
      ),
    );
  }
}

/// Opens the comparison with [user]. `true`: the numbers matched.
Future<bool> compareSafetyNumber(
  BuildContext context,
  CoreService core,
  UserRef user,
  String name,
) async =>
    await Navigator.of(context).push(
      MaterialPageRoute<bool>(
        builder: (_) => CompareScreen(core: core, user: user, name: name),
      ),
    ) ??
    false;

/// Types the groups this phone picked, or the whole number after too many wrong
/// entries.
class CompareScreen extends StatefulWidget {
  const CompareScreen({
    super.key,
    required this.core,
    required this.user,
    required this.name,
  });

  final CoreService core;
  final UserRef user;
  final String name;

  @override
  State<CompareScreen> createState() => _CompareScreenState();
}

class _CompareScreenState extends State<CompareScreen> {
  static const _groupDigits = 5;
  static const _allDigits = 60;

  /// The groups to type, counted from 0; `null` asks for the whole number.
  List<int>? _asked;
  List<TextEditingController> _fields = const [];
  bool _busy = true;
  bool _ready = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _begin();
  }

  @override
  void dispose() {
    for (final field in _fields) {
      field.dispose();
    }
    super.dispose();
  }

  Future<void> _begin() async {
    try {
      final asked = await widget.core.beginComparison(widget.user);
      if (!mounted) return;
      setState(() {
        for (final field in _fields) {
          field.dispose();
        }
        _asked = asked;
        _fields = List.generate(
          asked?.length ?? 1,
          (_) => TextEditingController(),
        );
        _ready = true;
      });
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  String _digits(TextEditingController field) =>
      field.text.replaceAll(RegExp(r'\s'), '');

  bool get _complete =>
      _ready &&
      _fields.every(
        (field) =>
            _digits(field).length ==
            (_asked == null ? _allDigits : _groupDigits),
      );

  Future<void> _compare() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final typed = [for (final field in _fields) _digits(field)];
      final same = _asked == null
          ? await widget.core.confirmWhole(widget.user, typed.single)
          : await widget.core.confirmTyped(widget.user, typed);
      if (!mounted) return;
      if (same) {
        Navigator.of(context).pop(true);
        return;
      }
      setState(() => _error = noMatchText(widget.name));
    } catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    }
    await _begin();
  }

  @override
  Widget build(BuildContext context) {
    final asked = _asked;
    Widget field(int i) => Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: TextField(
        key: ValueKey('compare-$i'),
        controller: _fields[i],
        keyboardType: TextInputType.number,
        autocorrect: false,
        enableSuggestions: false,
        maxLines: asked == null ? 3 : 1,
        inputFormatters: [FilteringTextInputFormatter.allow(RegExp(r'[0-9 ]'))],
        decoration: InputDecoration(
          labelText: asked == null
              ? 'All $_allDigits digits'
              : 'Group ${asked[i] + 1}',
          border: const OutlineInputBorder(),
        ),
        onChanged: (_) => setState(() {}),
      ),
    );
    return Scaffold(
      appBar: pageBar(title: const Text('Compare numbers')),
      body: ListView(
        padding: const EdgeInsets.all(24),
        children: [
          Text(compareHelp(widget.name), style: asTyped(context)),
          const SizedBox(height: 24),
          if (_ready && asked == null) ...[
            const Text(wholeNumberText),
            const SizedBox(height: 12),
          ],
          for (var i = 0; i < _fields.length; i++) field(i),
          if (_error case final error?)
            Padding(
              padding: const EdgeInsets.only(bottom: 12),
              child: Text(
                error,
                key: const Key('compare-error'),
                style: asTyped(
                  context,
                  TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
            ),
          FilledButton(
            key: const Key('compare-confirm'),
            onPressed: _complete && !_busy ? _compare : null,
            child: const Text('Compare'),
          ),
        ],
      ),
    );
  }
}

/// Re-trusts [user]'s changed safety number. The owner's is only taken after
/// comparing it (invite-proof). `true`: it is trusted now.
Future<bool> retrustUser(
  BuildContext context,
  CoreService core,
  UserRef user,
  String name,
) async {
  try {
    return await core.acknowledgeIdentityKey(user);
  } on CoreError catch (error) {
    if (error.kind != CoreErrorKind.notProven || !context.mounted) rethrow;
    return compareSafetyNumber(context, core, user, name);
  }
}
