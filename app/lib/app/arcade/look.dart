// theme-packs: Screens ask for parts, not themes. The places of the app a theme
// pack gives a look, the parts built for each, and what a pack chooses among
// them. A widget asks for its place here, never for the theme.
import 'package:flutter/material.dart';

/// The boxes: cards, buttons, fields, bubbles, avatars.
enum BoxLook {
  /// Lines drawn by hand.
  sketch,

  /// Straight lines.
  ruled,

  /// No lines: each box has a [Fills] colour of its own.
  filled,

  /// No lines, round and see-through; avatars are glossy balls.
  round;

  /// Whether boxes, rules and dividers have lines.
  bool get drawsLines => this == sketch || this == ruled;
}

/// What is behind a page.
enum BackdropLook { none, fire, balls }

/// The edge of the top bar.
enum BarEdgeLook { sketch, chain, none }

/// The bar of the phone's tabs.
enum TabsLook {
  bar,
  pushButtons,

  /// Only the chosen tab names itself, on the accent.
  filled,

  /// A floating round bar.
  balls,
}

/// The main actions of a page.
enum ActionLook { material, pushButton, ball }

/// The icons in lists and bars.
enum IconLook {
  /// They bob like sprites.
  bob,

  /// Flames burn in them, and the bars' icons go round.
  burn,
  still,

  /// They hop, and bounce when touched.
  pop,
}

/// How the rows of a page come in.
enum RowLook { slide, none, bounce }

/// How a message this user sends comes in.
enum SentLook { none, powerBall, bounce }

/// How a message of someone else comes in.
enum ReceivedLook { none, slide, bounce }

/// What a game going on in a chat is shown as above the chat.
enum GamesLook {
  /// A chip.
  chip,

  /// A sign that hangs from the chain under the top bar.
  hangingSign,
}

/// How another member's pet shows its state.
enum PetStateLook {
  /// A tint behind the pet.
  tint,

  /// A bar of five blocks over the pet.
  healthBar,
}

/// The card of a picture, a song or a video.
enum CardLook {
  /// A photo on white paper, taped on at a tilt.
  polaroid,

  /// A game cartridge in squares, upright.
  cartridge,
}

/// What text is written in.
enum FacePlace {
  title,

  /// Small labels.
  label,
  body,

  /// What people wrote, in a pack whose [body] changes its letters.
  written,
}

/// A font and how it is set.
@immutable
class Face {
  const Face({
    this.family,
    this.fallback,
    this.height,
    this.spacing = 0,
    this.spacingEm = 0,
    this.boldest = FontWeight.w700,
    this.variable = false,
  });

  /// Null for the phone's own font.
  final String? family;
  final List<String>? fallback;
  final double? height;

  /// The space between letters, in px and in parts of the text's size.
  final double spacing;
  final double spacingEm;

  /// The boldest weight the font has.
  final FontWeight boldest;

  /// Whether its weight is an axis of one font file.
  final bool variable;
}

/// The text styles a pack sets.
enum TextPlace {
  displayLarge,
  displayMedium,
  displaySmall,
  headlineLarge,
  headlineMedium,
  headlineSmall,
  titleLarge,
  titleMedium,
  titleSmall,
  labelLarge,
  labelMedium,
  labelSmall,
  bodyLarge,
  bodyMedium,
  bodySmall,
  button,
  textButton,
  segment,
  inputLabel,
  inputHint,
  inputError,
  inputHelper(optional: true),
  badge(optional: true),
  navLabel(optional: true),
  railLabel(optional: true),
  railLabelChosen(optional: true),
  tileTitle(optional: true),
  tileSubtitle(optional: true);

  const TextPlace({this.optional = false});

  /// Whether a pack may leave it to Material.
  final bool optional;
}

/// The palette's colours text is written in.
enum TextInk { text, muted, heading, button, onButton, error }

/// One text style.
@immutable
class TextLook {
  const TextLook(this.face, this.size, this.ink, [this.weight]);

  final FacePlace face;
  final double size;
  final TextInk ink;
  final FontWeight? weight;
}

/// What a theme pack chooses beside its colours.
@immutable
class Look {
  const Look({
    required this.boxes,
    required this.backdrop,
    required this.barEdge,
    required this.tabs,
    required this.actions,
    required this.icons,
    required this.rows,
    required this.sent,
    required this.received,
    required this.card,
    required this.petState,
    required this.games,
    required this.askew,
    required this.petsWalk,
    required this.movesByItself,
    required this.lineWidth,
    required this.ruleWidth,
    required this.rough,
    required this.shadow,
    required this.radius,
    required this.barHeight,
    required this.rowHeight,
    required this.avatar,
    required this.counter,
    required this.counterDigits,
    required this.sentTime,
    required this.hueFrom,
    required this.hueSpan,
    required this.faces,
    required this.styles,
  });

  final BoxLook boxes;
  final BackdropLook backdrop;
  final BarEdgeLook barEdge;
  final TabsLook tabs;
  final ActionLook actions;
  final IconLook icons;
  final RowLook rows;
  final SentLook sent;
  final ReceivedLook received;
  final CardLook card;
  final PetStateLook petState;
  final GamesLook games;

  /// Whether icons and buttons are set a little askew.
  final bool askew;

  /// Whether pets walk in the top bar and beside their people.
  final bool petsWalk;

  /// Whether anything moves without being touched.
  final bool movesByItself;

  /// How thick a box's line is.
  final double lineWidth;

  /// How thick the line under a top bar and over a bottom one is.
  final double ruleWidth;

  /// How far a box's corners sit off true, in px; 0 draws straight lines.
  final double rough;

  /// 1 for the hard offset shadows, 0 for none.
  final double shadow;

  /// The corner radius of a box; null for square ones.
  final double? radius;

  /// The height of a page's top bar; null for Material's.
  final double? barHeight;

  /// The least height of a row in a list of people or chats.
  final double? rowHeight;

  /// The radius of an avatar in such a row.
  final double avatar;

  /// The text size of a counter with no box of its own; null for a boxed one.
  final double? counter;

  /// The fewest digits a counter shows.
  final int counterDigits;

  /// How long a message takes to come in after it is sent; null for the part's
  /// own time.
  final Duration? sentTime;

  /// The hues avatars take: [hueSpan] degrees from [hueFrom].
  final double hueFrom;
  final double hueSpan;

  final Map<FacePlace, Face> faces;
  final Map<TextPlace, TextLook> styles;

  Face get body => faces[FacePlace.body]!;

  Face get label => faces[FacePlace.label]!;

  Face? get written => faces[FacePlace.written];

  /// Whether pages show what is behind them.
  bool get seeThrough => backdrop != BackdropLook.none;

  /// Whether the top bar has room for one line only.
  bool get thinBar => (barHeight ?? kToolbarHeight) < kToolbarHeight;
}
