import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:pickforge_brand/pickforge_brand.dart';

abstract final class Palette {
  static const canvas = ForgeColors.ground;
  static const surface = ForgeColors.surface1;
  static const raised = ForgeColors.surface2;
  static const border = ForgeColors.hairline;
  static const text = ForgeColors.ink;
  static const muted = ForgeColors.muted;
  static const faint = ForgeColors.muted;
  static const marble = ForgeColors.marble;
  static const onMarble = ForgeColors.onMarble;
  static const ember = ForgeColors.ember;
  static const emberWash = ForgeColors.selection;
  static const danger = ForgeColors.ember;
  static const error = ForgeColors.error;
}

const mono = 'IBM Plex Mono';
const _pill = StadiumBorder();

ThemeData buildTheme() {
  final base = const ForgeTheme().data;
  return base.copyWith(
    scaffoldBackgroundColor: Palette.canvas,
    appBarTheme: AppBarTheme(
      backgroundColor: Palette.canvas,
      surfaceTintColor: Colors.transparent,
      scrolledUnderElevation: 0,
      centerTitle: false,
      titleTextStyle: base.textTheme.titleLarge,
      systemOverlayStyle: const SystemUiOverlayStyle(
        statusBarColor: Colors.transparent,
        statusBarIconBrightness: Brightness.light,
        systemNavigationBarColor: Palette.canvas,
      ),
    ),
    navigationBarTheme: _navigationBar(),
    sliderTheme: SliderThemeData(
      activeTrackColor: Palette.marble,
      inactiveTrackColor: Palette.raised,
      thumbColor: Palette.marble,
      overlayColor: Palette.border,
      trackHeight: 4,
      tickMarkShape: SliderTickMarkShape.noTickMark,
    ),
    switchTheme: _switch(),
    inputDecorationTheme: _input(),
    bottomSheetTheme: const BottomSheetThemeData(
      backgroundColor: Palette.surface,
      surfaceTintColor: Colors.transparent,
      showDragHandle: true,
      dragHandleColor: Palette.muted,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(ForgeRadii.card)),
      ),
    ),
    dialogTheme: DialogThemeData(
      backgroundColor: Palette.surface,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(ForgeRadii.card)),
    ),
    snackBarTheme: SnackBarThemeData(
      behavior: SnackBarBehavior.floating,
      backgroundColor: Palette.raised,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(ForgeRadii.bubble)),
      contentTextStyle: const TextStyle(color: Palette.text, fontSize: 14),
      actionTextColor: Palette.ember,
    ),
    listTileTheme: ListTileThemeData(
      contentPadding: const EdgeInsets.symmetric(horizontal: ForgeSpacing.inset),
      iconColor: Palette.muted,
      titleTextStyle: base.textTheme.titleMedium,
      subtitleTextStyle: base.textTheme.bodySmall?.copyWith(color: Palette.muted),
    ),
    floatingActionButtonTheme: _floatingButton(),
    dividerTheme: const DividerThemeData(color: Palette.border, thickness: 1, space: 1),
    progressIndicatorTheme: const ProgressIndicatorThemeData(
      color: Palette.ember,
      linearTrackColor: Palette.raised,
    ),
    chipTheme: ChipThemeData(
      backgroundColor: Palette.raised,
      selectedColor: Palette.marble,
      side: BorderSide.none,
      labelStyle: TextStyle(
        fontSize: 13.5,
        fontWeight: FontWeight.w500,
        color: WidgetStateColor.resolveWith(
          (states) => states.contains(WidgetState.selected) ? Palette.onMarble : Palette.text,
        ),
      ),
      shape: _pill,
      checkmarkColor: Palette.onMarble,
    ),
  );
}

NavigationBarThemeData _navigationBar() => NavigationBarThemeData(
  backgroundColor: Palette.canvas,
  surfaceTintColor: Colors.transparent,
  indicatorColor: Palette.raised,
  indicatorShape: _pill,
  height: 68,
  labelTextStyle: WidgetStateProperty.resolveWith(
    (states) => TextStyle(
      fontSize: 12,
      fontWeight: FontWeight.w500,
      color: states.contains(WidgetState.selected) ? Palette.text : Palette.muted,
    ),
  ),
  iconTheme: WidgetStateProperty.resolveWith(
    (states) => IconThemeData(
      size: 22,
      color: states.contains(WidgetState.selected) ? Palette.marble : Palette.muted,
    ),
  ),
);

SwitchThemeData _switch() => SwitchThemeData(
  thumbColor: WidgetStateProperty.resolveWith(
    (states) => states.contains(WidgetState.selected) ? Palette.onMarble : Palette.muted,
  ),
  trackColor: WidgetStateProperty.resolveWith(
    (states) => states.contains(WidgetState.selected) ? Palette.marble : Palette.raised,
  ),
  trackOutlineColor: const WidgetStatePropertyAll(Colors.transparent),
);

InputDecorationTheme _input() => InputDecorationTheme(
  filled: true,
  fillColor: Palette.raised,
  contentPadding: const EdgeInsets.symmetric(horizontal: 18, vertical: 14),
  border: OutlineInputBorder(
    borderRadius: BorderRadius.circular(ForgeRadii.bubble),
    borderSide: BorderSide.none,
  ),
  focusedBorder: OutlineInputBorder(
    borderRadius: BorderRadius.circular(ForgeRadii.bubble),
    borderSide: const BorderSide(color: Palette.marble, width: 1.5),
  ),
  errorBorder: OutlineInputBorder(
    borderRadius: BorderRadius.circular(ForgeRadii.bubble),
    borderSide: const BorderSide(color: Palette.error),
  ),
  labelStyle: const TextStyle(color: Palette.muted),
  floatingLabelStyle: const TextStyle(color: Palette.marble),
  hintStyle: const TextStyle(color: Palette.muted),
);

FloatingActionButtonThemeData _floatingButton() => const FloatingActionButtonThemeData(
  backgroundColor: Palette.marble,
  foregroundColor: Palette.onMarble,
  elevation: 0,
  focusElevation: 0,
  hoverElevation: 0,
  highlightElevation: 0,
  extendedTextStyle: TextStyle(fontSize: 14.5, fontWeight: FontWeight.w600),
  shape: _pill,
);
