// la-pipopipette: the "new game" dialog (change `la-pipopipette`). Picks the
// board size (a recommended preset or a custom size, change
// `pipopipette-board-fit`), the roster (named invitees and/or open seats —
// seats are disabled in a DM) and an optional per-move clock, then hands the choice back to the
// chat screen, which calls the core. In the lobby it notes that the whole
// server can watch (la-pipopipette: Non-player members may spectate).

import 'package:flutter/material.dart';

import '../app/names.dart';
import '../app/theme.dart';
import '../core/core_service.dart';
import 'game_board_geometry.dart';

/// What the new-game dialog returns: the board and roster for `startGame`.
class NewGameChoice {
  const NewGameChoice({
    required this.boxRows,
    required this.boxCols,
    required this.invitees,
    required this.openSeats,
    required this.moveTimeoutMs,
  });

  /// Boxes vertically (height), chosen independently of [boxCols].
  final int boxRows;

  /// Boxes horizontally (width), chosen independently of [boxRows].
  final int boxCols;

  /// The named invited players (never includes the starter).
  final List<UserRef> invitees;

  /// Seats any member may claim (always 0 in a DM).
  final int openSeats;

  /// The per-move clock in milliseconds (0 = none).
  final int moveTimeoutMs;
}

/// The smallest box side the UI offers, matching `protocol::games::MIN_BOX_SIDE`.
/// The largest is the server-advertised maximum passed in per side.
const _minBoxes = 2;

/// The largest total player count the UI offers, matching
/// `protocol::games::MAX_PLAYERS`.
const _maxPlayers = 8;

/// The per-move clock options, in milliseconds (0 = none).
const _clockOptions = <(String, int)>[
  ('No clock', 0),
  ('30 seconds', 30000),
  ('1 minute', 60000),
  ('2 minutes', 120000),
];

/// Shows the new-game dialog and returns the chosen setup, or null if the user
/// cancels. [candidates] are the conversation members who may be invited (never
/// this user); [isDm] hides open seats and preselects the single peer; [isLobby]
/// shows the spectating note; [isChannel] lists no people and starts with one
/// open seat (channels: Channel games have open seats only).
Future<NewGameChoice?> showNewGameDialog(
  BuildContext context, {
  required List<UserRef> candidates,
  required UserNames names,
  required bool isDm,
  required bool isLobby,
  bool isChannel = false,
  required int maxBoxRows,
  required int maxBoxCols,
}) {
  return showDialog<NewGameChoice>(
    context: context,
    builder: (context) => _NewGameDialog(
      candidates: candidates,
      names: names,
      isDm: isDm,
      isLobby: isLobby,
      isChannel: isChannel,
      maxBoxRows: maxBoxRows,
      maxBoxCols: maxBoxCols,
    ),
  );
}

class _NewGameDialog extends StatefulWidget {
  const _NewGameDialog({
    required this.candidates,
    required this.names,
    required this.isDm,
    required this.isLobby,
    required this.isChannel,
    required this.maxBoxRows,
    required this.maxBoxCols,
  });

  final List<UserRef> candidates;
  final UserNames names;
  final bool isDm;
  final bool isLobby;
  final bool isChannel;

  /// The largest board side the server advertises, bounding each dropdown.
  final int maxBoxRows;
  final int maxBoxCols;

  @override
  State<_NewGameDialog> createState() => _NewGameDialogState();
}

class _NewGameDialogState extends State<_NewGameDialog> {
  late final List<BoardPreset> _presets =
      boardPresetsWithin(widget.maxBoxCols, widget.maxBoxRows);

  /// The chosen preset, or null for a custom size.
  BoardPreset? _preset;
  int _cols = _minBoxes;
  int _rows = _minBoxes;
  late int _openSeats = widget.isChannel ? 1 : 0;
  int _clockMs = 0;
  final Set<String> _invited = {};

  static String _key(UserRef u) => '${u.username}@${u.serverId}';

  /// A preferred side clamped into `[_minBoxes, advertised max]`.
  static int _clampSide(int preferred, int max) =>
      preferred.clamp(_minBoxes, max < _minBoxes ? _minBoxes : max);

  @override
  void initState() {
    super.initState();
    _preset = _presets.isEmpty ? null : _presets.first;
    _cols = _clampSide(_preset?.boxCols ?? 3, widget.maxBoxCols);
    _rows = _clampSide(_preset?.boxRows ?? 3, widget.maxBoxRows);
    // In a DM the single peer is the only invitee and is always in.
    if (widget.isDm && widget.candidates.isNotEmpty) {
      _invited.add(_key(widget.candidates.first));
    }
  }

  /// Total players: the starter, the named invitees and the open seats.
  int get _total => 1 + _invited.length + _openSeats;

  /// The most open seats that still fit under [_maxPlayers].
  int get _maxOpenSeats => (_maxPlayers - 1 - _invited.length).clamp(0, _maxPlayers);

  bool get _canStart => _total >= 2 && _total <= _maxPlayers;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return AlertDialog(
      key: const Key('new-game-dialog'),
      title: const Text('New game'),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('La Pipopipette', style: text.labelLarge),
            const SizedBox(height: 12),
            Text('Board', style: text.labelMedium),
            const SizedBox(height: 4),
            Wrap(
              spacing: 8,
              runSpacing: 4,
              children: [
                for (final p in _presets)
                  ChoiceChip(
                    key: Key('new-game-size-${p.label.toLowerCase()}'),
                    label: Text('${p.label} ${p.boxCols}×${p.boxRows}'),
                    selected: _preset == p,
                    onSelected: (_) => setState(() {
                      _preset = p;
                      _cols = p.boxCols;
                      _rows = p.boxRows;
                    }),
                  ),
                ChoiceChip(
                  key: const Key('new-game-size-custom'),
                  label: const Text('Custom'),
                  selected: _preset == null,
                  onSelected: (_) => setState(() => _preset = null),
                ),
              ],
            ),
            if (_preset == null)
              Row(
                children: [
                  DropdownButton<int>(
                    key: const Key('new-game-cols'),
                    value: _cols,
                    items: [
                      for (var n = _minBoxes; n <= widget.maxBoxCols; n++)
                        DropdownMenuItem(value: n, child: Text('$n')),
                    ],
                    onChanged: (v) => setState(() => _cols = v ?? _cols),
                  ),
                  const Padding(
                    padding: EdgeInsets.symmetric(horizontal: 8),
                    child: Text('×'),
                  ),
                  DropdownButton<int>(
                    key: const Key('new-game-rows'),
                    value: _rows,
                    items: [
                      for (var n = _minBoxes; n <= widget.maxBoxRows; n++)
                        DropdownMenuItem(value: n, child: Text('$n')),
                    ],
                    onChanged: (v) => setState(() => _rows = v ?? _rows),
                  ),
                  const SizedBox(width: 8),
                  Text('boxes across × down', style: text.bodySmall),
                ],
              ),
            const SizedBox(height: 8),
            if (!widget.isDm) ...[
              Text('Players', style: text.labelMedium),
              if (widget.isChannel)
                Text(
                  'Anyone in the channel can take an open seat.',
                  key: const Key('new-game-channel-note'),
                  style: text.bodySmall?.copyWith(
                    color: Theme.of(context).colorScheme.onSurfaceVariant,
                  ),
                ),
              for (final user in widget.candidates)
                CheckboxListTile(
                  key: Key('invite-${user.username}'),
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                  value: _invited.contains(_key(user)),
                  title: Text(widget.names.of(user), style: asTyped(context)),
                  onChanged: (on) => setState(() {
                    if (on ?? false) {
                      _invited.add(_key(user));
                    } else {
                      _invited.remove(_key(user));
                    }
                    if (_openSeats > _maxOpenSeats) _openSeats = _maxOpenSeats;
                  }),
                ),
              const SizedBox(height: 8),
              Row(
                children: [
                  const Expanded(child: Text('Open seats')),
                  IconButton(
                    key: const Key('new-game-seats-less'),
                    icon: const Icon(Icons.remove),
                    onPressed: _openSeats > 0
                        ? () => setState(() => _openSeats--)
                        : null,
                  ),
                  Text('$_openSeats', key: const Key('new-game-open-seats')),
                  IconButton(
                    key: const Key('new-game-seats-more'),
                    icon: const Icon(Icons.add),
                    onPressed: _openSeats < _maxOpenSeats
                        ? () => setState(() => _openSeats++)
                        : null,
                  ),
                ],
              ),
            ],
            const SizedBox(height: 8),
            Row(
              children: [
                const Text('Move clock'),
                const SizedBox(width: 12),
                DropdownButton<int>(
                  key: const Key('new-game-clock'),
                  value: _clockMs,
                  items: [
                    for (final (label, ms) in _clockOptions)
                      DropdownMenuItem(value: ms, child: Text(label)),
                  ],
                  onChanged: (v) => setState(() => _clockMs = v ?? _clockMs),
                ),
              ],
            ),
            if (widget.isLobby) ...[
              const SizedBox(height: 12),
              Text(
                'This game is in the lobby — everyone on the server can watch.',
                key: const Key('new-game-lobby-note'),
                style: text.bodySmall?.copyWith(
                  color: Theme.of(context).colorScheme.onSurfaceVariant,
                ),
              ),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          key: const Key('new-game-cancel'),
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('new-game-start'),
          onPressed: _canStart ? _start : null,
          child: const Text('Start'),
        ),
      ],
    );
  }

  void _start() {
    final invitees = [
      for (final user in widget.candidates)
        if (_invited.contains(_key(user))) user,
    ];
    Navigator.of(context).pop(
      NewGameChoice(
        boxRows: _rows,
        boxCols: _cols,
        invitees: invitees,
        openSeats: widget.isDm ? 0 : _openSeats,
        moveTimeoutMs: _clockMs,
      ),
    );
  }
}
