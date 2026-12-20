import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:velyntora_drawing/editor/controller.dart';
import 'package:velyntora_drawing/editor/home.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  for (final size in [const Size(1440, 960), const Size(380, 850)]) {
    testWidgets('home preserves the current project when continuing at $size', (
      tester,
    ) async {
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      late EditorController c;
      await tester.runAsync(() async {
        c = EditorController(await EngineWorker.start());
        await c.create(32, 24);
        await c.edit('adjust', {'kind': 'invert'});
      });
      var opened = false;
      await tester.pumpWidget(
        MaterialApp(
          home: DrawingHome(
            controller: c,
            hasDocument: true,
            onOpened: () => opened = true,
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Crear ilustración'), findsOneWidget);
      expect(find.text('Abrir proyecto'), findsOneWidget);
      await tester.ensureVisible(find.text('Continuar dibujo'));
      await tester.tap(find.text('Continuar dibujo'));
      await tester.pumpAndSettle();
      expect(opened, isTrue);
      expect(c.dirty, isTrue);
      expect(c.width, 32);
      expect(c.canUndo, isTrue);
      expect(tester.takeException(), isNull);
      await tester.ensureVisible(find.text('Cómo empezar'));
      await tester.tap(find.text('Cómo empezar'));
      await tester.pumpAndSettle();
      expect(find.text('Cerrar'), findsOneWidget);
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
      await tester.runAsync(() async {
        c.dispose();
        await c.closed;
      });
    });
  }
}
