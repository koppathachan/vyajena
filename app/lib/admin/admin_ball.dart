// app-ui: Bouncy Balls look. What only an admin does is a violet ball there: no
// contact, group or channel has that colour. The other themes show a plain icon.
import 'package:flutter/material.dart';

import '../app/arcade/balls.dart';
import '../app/arcade/motion.dart';
import '../app/arcade/tokens.dart';

const Color adminBallColor = Color(0xFFA78BFF);

/// [icon] on an admin's ball, hopping now and then at a moment taken from [id].
class AdminBall extends StatelessWidget {
  const AdminBall(
    this.icon, {
    super.key,
    required this.id,
    this.radius = ballRowRadius,
  });

  final IconData icon;
  final String id;
  final double radius;

  @override
  Widget build(BuildContext context) => context.look.actions != ActionLook.ball
      ? Icon(icon)
      : BouncingBall(
          phase: floatPhase(id),
          child: Container(
            width: radius * 2,
            height: radius * 2,
            alignment: Alignment.center,
            decoration: ballDecoration(adminBallColor),
            child: Icon(icon, size: radius, color: ballInk),
          ),
        );
}
