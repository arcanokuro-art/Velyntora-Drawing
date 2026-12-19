import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:velyntora_drawing/editor/color_curves_dialog.dart';

void main() {
  test(
    'curve draft interpolates integer tables without changing other channels',
    () {
      final c = ColorCurves();
      expect(c.table(0), List.generate(256, (i) => i));
      c.channels[1] = [
        const Offset(0, 0),
        const Offset(128, 200),
        const Offset(255, 255),
      ];
      expect(c.table(1)[64], 100);
      expect(c.table(1)[128], 200);
      expect(c.table(2)[128], 128);
      expect(c.tables.length, 5);
    },
  );
  for (final width in [380.0, 1200.0]) {
    testWidgets(
      'curve controls apply all channels and cancel on width $width',
      (tester) async {
        tester.view.physicalSize = Size(width, 900);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.resetPhysicalSize);
        addTearDown(tester.view.resetDevicePixelRatio);
        List<List<int>>? result;
        await tester.pumpWidget(
          MaterialApp(
            home: Builder(
              builder: (context) => Scaffold(
                body: TextButton(
                  onPressed: () async {
                    result = await showDialog<List<List<int>>>(
                      context: context,
                      builder: (_) => const ColorCurvesDialog(),
                    );
                  },
                  child: const Text('Abrir'),
                ),
              ),
            ),
          ),
        );
        await tester.tap(find.text('Abrir'));
        await tester.pumpAndSettle();
        await tester.ensureVisible(find.text('Añadir punto'));
        await tester.tap(find.text('Añadir punto'));
        await tester.pumpAndSettle();
        expect(find.text('Punto 2: 128 → 128'), findsOneWidget);
        final slider = tester.widget<Slider>(
          find.byKey(const Key('color-curve-output')),
        );
        slider.onChanged!(200);
        await tester.pump();
        await tester.tap(find.text('Aplicar'));
        await tester.pumpAndSettle();
        expect(result![0][128], 200);
        expect(result![1][128], 128);
        expect(tester.takeException(), isNull);
        final confirmed = result;
        await tester.tap(find.text('Abrir'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Cancelar'));
        await tester.pumpAndSettle();
        expect(result, isNull);
        expect(confirmed![0][128], 200);
      },
    );
  }
}
