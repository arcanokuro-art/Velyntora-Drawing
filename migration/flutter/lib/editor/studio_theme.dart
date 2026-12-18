import 'package:material_ui/material_ui.dart';

/// Shared light studio palette. Accent follows the violet Velyntora emblem.
abstract final class StudioTheme {
  static const primary = Color(0xff8800ff);
  static const background = Color(0xfff7f6fa);
  static const panel = Color(0xffffffff);
  static const canvasSurround = Color(0xffe9e7ee);
  static const selection = Color(0xfff0e3ff);
  static const border = Color(0xffdedbe6);
  static const text = Color(0xff252131);
  static const secondaryText = Color(0xff686174);

  static ThemeData get light => ThemeData(
    useMaterial3: true,
    brightness: Brightness.light,
    scaffoldBackgroundColor: background,
    colorScheme:
        ColorScheme.fromSeed(
          seedColor: primary,
          brightness: Brightness.light,
        ).copyWith(
          primary: primary,
          onPrimary: panel,
          primaryContainer: selection,
          onPrimaryContainer: text,
          surface: panel,
          onSurface: text,
          outline: secondaryText,
          outlineVariant: border,
        ),
    dividerColor: border,
    iconTheme: const IconThemeData(color: secondaryText, size: 21),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        minimumSize: const Size(44, 44),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
        side: const BorderSide(color: border),
      ),
    ),
    sliderTheme: const SliderThemeData(
      activeTrackColor: primary,
      thumbColor: primary,
      inactiveTrackColor: border,
    ),
  );
}
