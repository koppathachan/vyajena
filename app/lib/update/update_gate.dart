// app-ui: Update nudge. Wraps the app's home with the update nudge (change
// `update-nudge`): a blocking "please update" screen below the server's minimum
// app version (shown instead of the chat, so the user never reaches the opaque
// connection failure), a dismissible "update available" banner below the latest
// (above the chat, never modal), or the child unchanged. Blocking takes
// precedence. The states come from [CoreService.updateStatus], evaluated on the
// `GetServerInfo` advisory before connect.
import 'package:flutter/material.dart';

import '../core/core_service.dart';
import 'must_update_screen.dart';
import 'update_banner.dart';

/// Gates [child] on the core's update-nudge state.
class UpdateGate extends StatelessWidget {
  const UpdateGate({super.key, required this.core, required this.child});

  final CoreService core;
  final Widget child;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<UpdateStatus>(
    valueListenable: core.updateStatus,
    builder: (context, status, _) => switch (status) {
      UpdateStatus.mustUpdate => MustUpdateScreen(core: core),
      UpdateStatus.updateAvailable => Column(
        children: [
          UpdateBanner(onDismiss: core.dismissUpdateBanner),
          Expanded(child: child),
        ],
      ),
      UpdateStatus.none => child,
    },
  );
}
