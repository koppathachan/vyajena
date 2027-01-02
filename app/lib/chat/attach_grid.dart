// app-shell: Attachment grid. What can be attached in a chat, as icon tiles in
// the look of the theme. The composer decides which tiles there are and what
// each does.
import 'package:flutter/material.dart';

import '../app/arcade/arcade_border.dart';
import '../app/arcade/balls.dart';
import '../app/arcade/sketch.dart';
import '../app/arcade/tokens.dart';
import '../app/theme.dart';

const double _iconBox = 56;
const double _tileWidth = 100;
const double _gap = 8;

/// One thing the attachment sheet offers. Tapping it closes the sheet with
/// [choice].
class AttachTile extends StatelessWidget {
  const AttachTile({
    super.key,
    required this.choice,
    required this.icon,
    required this.label,
    this.disabledReason,
  });

  final String choice;
  final IconData icon;
  final String label;

  /// Why the tile cannot be used now; null when it can.
  final String? disabledReason;

  bool get enabled => disabledReason == null;

  Widget _icon(BuildContext context) {
    final t = context.arcade;
    final scheme = Theme.of(context).colorScheme;
    if (t.look.boxes == BoxLook.round) {
      return Container(
        width: _iconBox,
        height: _iconBox,
        decoration: enabled
            ? ballDecoration(ballColorFor(label))
            : BoxDecoration(shape: BoxShape.circle, color: t.glass),
        child: Icon(icon, color: enabled ? ballInk : t.disabled),
      );
    }
    return Askew(
      seed: sketchSeed(label),
      degrees: 2,
      child: Container(
        width: _iconBox,
        height: _iconBox,
        decoration: sketchBox(
          rough: t.rough,
          radius: t.radius,
          fill: enabled ? scheme.primary : t.card,
          border: enabled ? scheme.outline : t.disabled,
          shadow: enabled ? buttonShadow * t.shadowScale : 0,
          shadowColor: scheme.shadow,
          seed: sketchSeed(label),
        ),
        child: Icon(icon, color: enabled ? scheme.onPrimary : t.disabled),
      ),
    );
  }

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: Semantics(
      button: true,
      enabled: enabled,
      child: InkWell(
        onTap: enabled ? () => Navigator.of(context).pop(choice) : null,
        borderRadius: BorderRadius.circular(context.arcade.radius ?? 0),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              _icon(context),
              const SizedBox(height: 8),
              Text(
                label,
                textAlign: TextAlign.center,
                style: Theme.of(context).textTheme.bodyMedium?.copyWith(
                  color: enabled ? null : context.arcade.disabled,
                ),
              ),
            ],
          ),
        ),
      ),
    ),
  );
}

/// The attachment sheet's content: [tiles] in rows of as many as fit, and under
/// them why a tile cannot be used.
class AttachGrid extends StatelessWidget {
  const AttachGrid({super.key, required this.tiles});

  final List<AttachTile> tiles;

  @override
  Widget build(BuildContext context) => SafeArea(
    child: SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(16, 16, 16, 12),
      child: LayoutBuilder(
        builder: (context, box) {
          final wanted = MediaQuery.textScalerOf(context).scale(_tileWidth);
          final columns = ((box.maxWidth + _gap) ~/ (wanted + _gap)).clamp(
            2,
            6,
          );
          final width = (box.maxWidth - _gap * (columns - 1)) / columns;
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Wrap(
                spacing: _gap,
                runSpacing: _gap,
                children: [
                  for (final tile in tiles)
                    SizedBox(width: width.floorToDouble(), child: tile),
                ],
              ),
              for (final tile in tiles)
                if (tile.disabledReason case final reason?)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: Text(
                      '${tile.label}: $reason',
                      textAlign: TextAlign.center,
                      style: asTyped(
                        context,
                        Theme.of(context).textTheme.bodySmall,
                      ),
                    ),
                  ),
            ],
          );
        },
      ),
    ),
  );
}
