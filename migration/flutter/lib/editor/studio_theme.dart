import 'package:material_ui/material_ui.dart';

/// Shared light studio palette. Accent follows the violet Velyntora emblem.
abstract final class StudioTheme {
  static const primary = Color(0xff8500ff);
  static const background = Color(0xfff7f8fb);
  static const panel = Color(0xffffffff);
  static const canvasSurround = Color(0xffeff0f5);
  static const selection = Color(0xffeee2ff);
  static const border = Color(0xffdfe1e8);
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
    fontFamily: 'Roboto',
    textTheme: ThemeData.light().textTheme
        .apply(fontFamily: 'Roboto', bodyColor: text, displayColor: text)
        .copyWith(
          bodyMedium: const TextStyle(
            fontFamily: 'Roboto',
            fontSize: 15,
            color: text,
          ),
          bodyLarge: const TextStyle(
            fontFamily: 'Roboto',
            fontSize: 16,
            color: text,
          ),
        ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(foregroundColor: text),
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
      trackHeight: 4,
      thumbShape: RoundSliderThumbShape(enabledThumbRadius: 7),
      overlayShape: RoundSliderOverlayShape(overlayRadius: 14),
      activeTrackColor: primary,
      thumbColor: primary,
      inactiveTrackColor: border,
    ),
  );
}
