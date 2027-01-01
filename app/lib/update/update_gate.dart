// app-ui: Update nudge. Two layers of the update nudge (change `update-nudge`).
// [MustUpdateCover] wraps the whole navigator, so the blocking "please update"
// screen below the server's minimum app version covers every open screen, a
// chat or a game included, the moment the core reports it. [UpdateGate] wraps
// the home with the dismissible "update available" banner below the latest
// (above the chat, never modal). Blocking takes precedence. The states come from
// [CoreService.updateStatus]: the `GetServerInfo` advisory before connect, or the
// server refusing this app at any point.
import 'package:flutter/material.dart';

import '../app/arcade/page_backdrop.dart';
import '../core/core_service.dart';
import 'must_update_screen.dart';
import 'update_banner.dart';

/// Covers [child], the app's navigator, with the blocking update screen while
/// the core's update-nudge state is [UpdateStatus.mustUpdate]. The navigator
/// stays mounted underneath, hidden and inert, so a successful retry returns to
/// where the user was.
class MustUpdateCover extends StatelessWidget {
  const MustUpdateCover({super.key, required this.core, required this.child});

  final CoreService core;
  final Widget child;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<UpdateStatus>(
    valueListenable: core.updateStatus,
    child: child,
    builder: (context, status, child) {
      final blocked = status == UpdateStatus.mustUpdate;
      return Stack(
        fit: StackFit.expand,
        children: [
          Offstage(
            offstage: blocked,
            child: TickerMode(
              enabled: !blocked,
              child: ExcludeFocus(excluding: blocked, child: child!),
            ),
          ),
          if (blocked) PageBackdrop(child: MustUpdateScreen(core: core)),
        ],
      );
    },
  );
}

/// Shows the dismissible "update available" banner above [child].
class UpdateGate extends StatelessWidget {
  const UpdateGate({super.key, required this.core, required this.child});

  final CoreService core;
  final Widget child;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<UpdateStatus>(
    valueListenable: core.updateStatus,
    builder: (context, status, _) => switch (status) {
      UpdateStatus.updateAvailable => Column(
        children: [
          UpdateBanner(onDismiss: core.dismissUpdateBanner),
          Expanded(child: child),
        ],
      ),
      UpdateStatus.mustUpdate || UpdateStatus.none => child,
    },
  );
}
