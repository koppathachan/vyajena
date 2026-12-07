// app-ui: invite-verified-identity badges. A two-tier verified badge shown
// against a member — invite-provenance or the stronger shared-secret — plus the
// admin's intrinsic badge. It is not an out-of-band safety-number comparison
// (design D5): the badge is the admin's attestation, re-verified by the core
// against the admin's pinned key and the member's pinned key.
import 'package:flutter/material.dart';

import '../core/core_service.dart';

/// The icon, label and colour for a [VerifiedStatus]. `null` for
/// [VerifiedStatus.unverified], which draws no badge.
({IconData icon, String label, Color color})? badgeStyle(
  VerifiedStatus status,
  ColorScheme scheme,
) {
  switch (status) {
    case VerifiedStatus.unverified:
      return null;
    case VerifiedStatus.invite:
      return (
        icon: Icons.verified_user_outlined,
        label: 'Verified · invite',
        color: scheme.primary,
      );
    case VerifiedStatus.challenge:
      return (
        icon: Icons.verified_outlined,
        label: 'Verified · shared secret',
        color: scheme.primary,
      );
    case VerifiedStatus.admin:
      return (
        icon: Icons.shield_outlined,
        label: 'Admin',
        color: scheme.primary,
      );
    case VerifiedStatus.revoked:
      return (
        icon: Icons.gpp_bad_outlined,
        label: 'Verification revoked',
        color: scheme.error,
      );
  }
}

/// A small inline badge for a member's verified-identity [status]. Shows
/// nothing when unverified.
class VerifiedBadge extends StatelessWidget {
  const VerifiedBadge({super.key, required this.status, this.compact = false});

  /// The member's badge status.
  final VerifiedStatus status;

  /// When true, shows only the icon (for dense lists); otherwise icon + label.
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final style = badgeStyle(status, scheme);
    if (style == null) return const SizedBox.shrink();
    if (compact) {
      return Tooltip(
        message: style.label,
        child: Icon(key: const Key('verified-badge'), style.icon, size: 18, color: style.color),
      );
    }
    return Row(
      key: const Key('verified-badge'),
      mainAxisSize: MainAxisSize.min,
      children: [
        Icon(style.icon, size: 18, color: style.color),
        const SizedBox(width: 4),
        Text(
          style.label,
          style: Theme.of(
            context,
          ).textTheme.labelMedium?.copyWith(color: style.color),
        ),
      ],
    );
  }
}
