// app-ui: Themed Vyrds board. The colours the board of the `vyrds_ui` package
// takes from the app's theme. Its shapes and lines are the package's own.
import 'package:flutter/material.dart';
import 'package:vyrds_ui/vyrds_ui.dart' show VyrdsTheme;

import '../app/arcade/tokens.dart';

/// The board's colours under [t]: lavender, a cabinet's screen, or the package's
/// standard ones in the themes that have none of their own.
VyrdsTheme vyrdsTheme(ArcadeTokens t) => t.cabinet
    ? _cabinet
    : !t.handwritten
    ? VyrdsTheme.standard
    : t.brightness == Brightness.dark
    ? _lavenderDark
    : _lavenderLight;

const _lavenderLight = VyrdsTheme(
  ground: Color(0xFFEFE8FB),
  boardGround: Color(0xFFB9A9DF),
  cell: Color(0xFFF6F1FF),
  letterMultiplier2: Color(0xFFB9D5F5),
  letterMultiplier3: Color(0xFF86AEEA),
  wordMultiplier2: Color(0xFFF5B8D3),
  wordMultiplier3: Color(0xFF7A3FB0),
  bonusMarkDark: Color(0xFF241A3F),
  bonusMarkPale: Color(0xFFFFFFFF),
  centreRing: Color(0xFF6A55A6),
  tileFace: Color(0xFF4A3580),
  tileEdge: Color(0xFF6A55A6),
  tileLetter: Color(0xFFFFFFFF),
  tilePoints: Color(0xFFDCD0F7),
  waitingEdge: Color(0xFFE0559A),
  lastMoveEdge: Color(0xFFA48BE8),
  panel: Color(0xFFFBF8FF),
  panelEdge: Color(0xFF6A55A6),
  rackGap: Color(0xFFE2D8F6),
  text: Color(0xFF2C2147),
  textMuted: Color(0xFF574A78),
  accent: Color(0xFF6344AE),
  warning: Color(0xFFA3173F),
  buttonFace: Color(0xFFD5C6F5),
  buttonText: Color(0xFF2C2147),
  buttonPrimaryFace: Color(0xFF6344AE),
  buttonPrimaryText: Color(0xFFFFFFFF),
  buttonDisabledFace: Color(0xFFE3DAF4),
  buttonDisabledText: Color(0xFF605580),
  buttonPressed: Color(0x332C2147),
);

const _lavenderDark = VyrdsTheme(
  ground: Color(0xFF1E1733),
  boardGround: Color(0xFF110C1F),
  cell: Color(0xFF322753),
  letterMultiplier2: Color(0xFFB9D5F5),
  letterMultiplier3: Color(0xFF86AEEA),
  wordMultiplier2: Color(0xFFF5B8D3),
  wordMultiplier3: Color(0xFF7A3FB0),
  bonusMarkDark: Color(0xFF241A3F),
  bonusMarkPale: Color(0xFFFFFFFF),
  centreRing: Color(0xFFA995E0),
  tileFace: Color(0xFFF1EBFF),
  tileEdge: Color(0xFFA995E0),
  tileLetter: Color(0xFF2C2147),
  tilePoints: Color(0xFF574A78),
  waitingEdge: Color(0xFFFF7EBB),
  lastMoveEdge: Color(0xFF8F6FE8),
  panel: Color(0xFF2B2247),
  panelEdge: Color(0xFFA995E0),
  rackGap: Color(0xFF3A2E5E),
  text: Color(0xFFF1EBFF),
  textMuted: Color(0xFFBDB0DD),
  accent: Color(0xFFC9B5FA),
  warning: Color(0xFFFF9DB0),
  buttonFace: Color(0xFF4D3C85),
  buttonText: Color(0xFFF7F2FF),
  buttonPrimaryFace: Color(0xFFC9B5FA),
  buttonPrimaryText: Color(0xFF241A3F),
  buttonDisabledFace: Color(0xFF2A2146),
  buttonDisabledText: Color(0xFF9A8DBB),
  buttonPressed: Color(0x33F1EBFF),
);

/// A cabinet's screen is dark by day too.
const _cabinet = VyrdsTheme(
  ground: Color(0xFF050507),
  boardGround: Color(0xFF000000),
  cell: Color(0xFF101630),
  letterMultiplier2: Color(0xFF35E0FF),
  letterMultiplier3: Color(0xFF5C86FF),
  wordMultiplier2: Color(0xFFFFE100),
  wordMultiplier3: Color(0xFFD4001F),
  bonusMarkDark: Color(0xFF050507),
  bonusMarkPale: Color(0xFFFFFFFF),
  centreRing: Color(0xFF3F74FF),
  tileFace: Color(0xFFF4F4F4),
  tileEdge: Color(0xFF99A0B4),
  tileLetter: Color(0xFF050507),
  tilePoints: Color(0xFF33384A),
  waitingEdge: Color(0xFFFF4040),
  lastMoveEdge: Color(0xFF3DFF6E),
  panel: Color(0xFF0C0D16),
  panelEdge: Color(0xFF3F74FF),
  rackGap: Color(0xFF101630),
  text: Color(0xFFF4F4F4),
  textMuted: Color(0xFFA9AFC6),
  accent: Color(0xFFFFE100),
  warning: Color(0xFFFF7ACB),
  buttonFace: Color(0xFF1C3FE0),
  buttonText: Color(0xFFFFFFFF),
  buttonPrimaryFace: Color(0xFFFFE100),
  buttonPrimaryText: Color(0xFF050507),
  buttonDisabledFace: Color(0xFF11152A),
  buttonDisabledText: Color(0xFF7E86A8),
  buttonPressed: Color(0x33F4F4F4),
);
