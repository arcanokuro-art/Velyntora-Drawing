import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:velyntora_drawing/editor/controller.dart';
import 'package:velyntora_drawing/editor/dimensions_dialog.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  test('geometry and disk history travel through FFI and controller dimensions update', () async {
    final dir = await Directory.systemTemp.createTemp('velyntora-dimensions-');
    final c = EditorController(await EngineWorker.start());
    try {
      await c.create(128, 64);
      await c.engine.command({
        'op': 'configure_history',
        'handle': c.handle,
        'path': dir.path,
      });
      await c.engine.command({
        'op': 'history_budget',
        'handle': c.handle,
        'bytes': 16 * 1024,
      });
      await c.edit('adjust', {'kind': 'invert'});
      await c.edit('resize_image', {
        'width': 256,
        'height': 128,
        'method': 'nearest',
      });
      expect(c.width, 256);
      expect(c.height, 128);
      await c.edit('undo');
      expect(c.width, 128);
      expect(c.height, 64);
      await c.edit('redo');
      expect(c.width, 256);
      final pdf = await c.engine.bytes('printPdf', {
        'handle': c.handle,
        'page_width': 612.0,
        'page_height': 792.0,
        'margin': 18.0,
      });
      expect(
        String.fromCharCodes(pdf).contains('/MediaBox [0 0 612 792]'),
        isTrue,
      );
    } finally {
      c.dispose();
      await c.closed;
      await dir.delete(recursive: true);
    }
  });
  test('crop rectangle needs no selection, cancellation is inert and one undo restores every layer', () async {
    final c = EditorController(await EngineWorker.start());
    try {
      await c.create(128,96);
      await c.edit('shape', {'kind':'Rectángulo relleno','x0':10,'y0':10,'x1':80,'y1':70,'size':3,'color':0xff8844cc,'opacity':1});
      await c.layer('add', c.active);
      await c.edit('shape', {'kind':'Elipse rellena','x0':30,'y0':20,'x1':90,'y1':80,'size':3,'color':0xff228855,'opacity':1});
      final before = await c.save();
      await c.startCrop();
      c.updateCrop(const Rect.fromLTRB(10,12,80,72));
      c.cancelCrop();
      expect(await c.save(),before);
      await c.startCrop();
      c.updateCrop(const Rect.fromLTRB(10,12,80,72));
      await c.applyCrop();
      expect([c.width,c.height],[70,60]);
      expect(c.tool,isNot('Recortar'));
      await c.edit('undo');
      expect([c.width,c.height],[128,96]);
      expect(await c.save(),before);
      await expectLater(c.edit('crop_rect',{'left':0,'top':0,'right':129,'bottom':30}),throwsStateError);
      expect(await c.save(),before);
    } finally { c.dispose(); await c.closed; }
  });
  for (final width in [380.0, 1200.0]) {
    testWidgets('dimensions validate inputs and keep aspect at width $width', (
      tester,
    ) async {
      tester.view.physicalSize = Size(width, 850);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      Map<String, dynamic>? result;
      await tester.pumpWidget(
        MaterialApp(
          home: Builder(
            builder: (context) => Scaffold(
              body: TextButton(
                onPressed: () async {
                  result = await showDialog<Map<String, dynamic>>(
                    context: context,
                    builder: (_) => const DimensionsDialog(
                      width: 200,
                      height: 100,
                      canvas: false,
                    ),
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
      await tester.enterText(find.byKey(const Key('dimension-width')), '400');
      await tester.pump();
      expect(
        tester
            .widget<TextField>(find.byKey(const Key('dimension-height')))
            .controller!
            .text,
        '200',
      );
      await tester.enterText(find.byKey(const Key('dimension-width')), '99999');
      await tester.tap(find.text('Aplicar'));
      await tester.pumpAndSettle();
      expect(
        find.text('Cada lado debe medir entre 1 y 6000 píxeles.'),
        findsOneWidget,
      );
      expect(result, isNull);
      await tester.enterText(find.byKey(const Key('dimension-width')), '400');
      await tester.tap(find.text('Aplicar'));
      await tester.pumpAndSettle();
      expect(result!['width'], 400);
      expect(result!['height'], 200);
      expect(tester.takeException(), isNull);
    });
  }
}
