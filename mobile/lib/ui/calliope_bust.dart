import 'package:flutter/material.dart';
import 'package:pickforge_brand/pickforge_brand.dart';

import 'theme.dart';

enum CalliopeState {
  idle('idle', ForgeFennecState.idle),
  needsYou('needs you', ForgeFennecState.attention),
  sleeping('sleeping', ForgeFennecState.sleeping);

  const CalliopeState(this.label, this.pose);

  final String label;
  final ForgeFennecState pose;
  Color get labelColor => this == CalliopeState.needsYou ? Palette.ember : Palette.muted;
}

/// The assistant portrait is decorative. The surrounding screen supplies
/// the state label or the action that needs attention.
class CalliopeBust extends StatelessWidget {
  const CalliopeBust({
    super.key,
    required this.state,
    this.width = 110,
    this.height = 132,
    this.animate = true,
  });

  final CalliopeState state;
  final double width;
  final double height;
  final bool animate;

  @override
  Widget build(BuildContext context) => ForgeFennec(
    character: ForgeFennecCharacter.caliope,
    state: state.pose,
    primary: state == CalliopeState.needsYou ? Palette.ember : Palette.marble,
    size: Size(width, height),
    animate: animate,
  );
}
