// game-exit: A played game can be left while the referee is away (change
// `clear-stuck-games`). A player whose device holds only the public table, as
// after the referee came back or on a device it has not dealt to yet.
import 'package:vyrds_ui/vyrds_ui.dart';

/// The public table of a game being played, for a player of it who waits for
/// their own view: they are no watcher, so the game widget draws their place
/// with no tiles. No seat is named as theirs, so it offers no move but the
/// resignation, which goes to [onResign].
class VyrdsSeatWaitingBackend implements GameBackend {
  const VyrdsSeatWaitingBackend(this._table, {required this.onResign});

  /// The table as a watcher gets it.
  final GameBackend _table;

  final Future<void> Function() onResign;

  /// A seat number no player holds.
  static const _noSeat = -1;

  @override
  Stream<GameSnapshot> get snapshots => _table.snapshots.map(
    (table) => table.phase == GamePhase.active
        ? GameSnapshot(
            ruleset: table.ruleset,
            phase: table.phase,
            seat: _noSeat,
            seats: table.seats,
            board: table.board,
            bagCount: table.bagCount,
            toMove: table.toMove,
            moveNumber: table.moveNumber,
            lastMove: table.lastMove,
          )
        : table,
  );

  @override
  Future<MovePreview> preview(List<TilePlacement> placements) =>
      _table.preview(placements);

  @override
  Future<MoveResult> place(List<TilePlacement> placements) =>
      _table.place(placements);

  @override
  Future<MoveResult> exchange(List<RackTile> tiles) => _table.exchange(tiles);

  @override
  Future<MoveResult> pass() => _table.pass();

  @override
  Future<MoveResult> resign() async {
    await onResign();
    return const MoveResult();
  }
}
