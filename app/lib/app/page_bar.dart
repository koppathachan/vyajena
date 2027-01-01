// The app bar of every page: the theme's, with Arcade Max's chain under it.
import 'package:flutter/material.dart';

import 'arcade/chain.dart';

/// An app bar in the theme's look. A page over a picture, which is black in
/// every theme, uses a plain [AppBar].
AppBar pageBar({
  Key? key,
  Widget? leading,
  Widget? title,
  double? titleSpacing,
  bool? centerTitle,
  List<Widget>? actions,
}) => AppBar(
  key: key,
  leading: leading,
  title: title,
  titleSpacing: titleSpacing,
  centerTitle: centerTitle,
  actions: actions,
  flexibleSpace: const HeaderChain(),
);
