import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:velyntora_drawing/editor/controller.dart';
import 'package:velyntora_drawing/editor/object_model.dart';
import 'package:velyntora_drawing/editor/object_dialog.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  testWidgets(
    'text is editable after a real Rust save/load and an edit is one undo',
    (tester) async {
      await tester.runAsync(() async {
        final c = EditorController(await EngineWorker.start());
        ObjectDraft? original, reopened;
        try {
          await c.create(320, 240);
          original = await ObjectDraft.textDraft(
            c.width,
            c.height,
            const Color(0xff804020),
          );
          original.text!['content'] = 'México 日本語\nVelyntora';
          original.text!['style'] = [24, 0xff804020.toSigned(32), 2, 3, 260];
          await original.renderText();
          await c.applyObject(
            original.metadata,
            original.encoded,
            await original.rgba(),
          );
          expect(c.layers.length, 2);
          expect(c.retainedObject!['text']['content'], 'México 日本語\nVelyntora');
          final project = await c.save();
          await c.open(project, 'texto.vlycore');
          reopened = await ObjectDraft.decode(
            await c.objectSource(),
            c.width,
            c.height,
            retained: c.retainedObject,
          );
          expect(reopened.newLayer, isFalse);
          expect(reopened.text!['style'], [
            24,
            0xff804020.toSigned(32),
            2,
            3,
            260,
          ]);
          reopened.text!['content'] = 'Texto corregido';
          await reopened.renderText();
          reopened.transform[8] = 90;
          reopened.transform[6] = -reopened.transform[6];
          await c.applyObject(
            reopened.metadata,
            reopened.encoded,
            await reopened.rgba(),
          );
          expect(c.layers.length, 2);
          expect(c.retainedObject!['text']['content'], 'Texto corregido');
          await c.edit('undo');
          expect(c.retainedObject!['text']['content'], 'México 日本語\nVelyntora');
          expect(await c.save(), project);
          await c.edit('redo');
          expect(c.retainedObject!['text']['content'], 'Texto corregido');
        } finally {
          original?.dispose();
          reopened?.dispose();
          c.dispose();
        }
      });
    },
  );
  testWidgets(
    'encoded image source survives transforms and rasterization is undoable',
    (tester) async {
      await tester.runAsync(() async {
        final recorder = ui.PictureRecorder();
        final canvas = Canvas(recorder);
        canvas.drawRect(
          const Rect.fromLTWH(0, 0, 8, 8),
          Paint()..color = const Color(0xffff0000),
        );
        final picture = recorder.endRecording();
        final image = await picture.toImage(8, 8);
        picture.dispose();
        final png = await image.toByteData(format: ui.ImageByteFormat.png);
        image.dispose();
        final c = EditorController(await EngineWorker.start());
        ObjectDraft? draft;
        try {
          await c.create(32, 32);
          draft = await ObjectDraft.decode(png!.buffer.asUint8List(), 32, 32);
          draft.transform[8] = 30;
          await c.applyObject(
            draft.metadata,
            draft.encoded,
            await draft.rgba(),
          );
          expect(await c.objectSource(), png.buffer.asUint8List());
          expect(c.retainedObject!['transform'][8], 30);
          await c.edit('rasterize_object');
          expect(c.retainedObject, isNull);
          await c.edit('undo');
          expect(c.retainedObject, isNotNull);
          expect(await c.objectSource(), png.buffer.asUint8List());
        } finally {
          draft?.dispose();
          c.dispose();
        }
      });
    },
  );
  for (final width in [1440.0, 430.0]) {
    testWidgets('object dialog fits a $width pixel wide screen', (
      tester,
    ) async {
      tester.view.physicalSize = Size(width, 900);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      late EditorController c;
      late ObjectDraft draft;
      await tester.runAsync(() async {
        c = EditorController(await EngineWorker.start());
        await c.create(320, 240);
        draft = await ObjectDraft.textDraft(320, 240, const Color(0xff000000));
      });
      await tester.pumpWidget(
        MaterialApp(
          theme: ThemeData.dark(),
          home: Scaffold(
            body: ObjectEditorDialog(controller: c, draft: draft),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Texto editable'), findsOneWidget);
      expect(find.text('Aplicar'), findsOneWidget);
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
      draft.dispose();
      c.dispose();
    });
  }
  testWidgets('invalid encoded sources are rejected cleanly', (tester) async {
    await tester.runAsync(() async {
      await expectLater(
        ObjectDraft.decode(Uint8List.fromList([1, 2, 3]), 100, 100),
        throwsA(isA<Exception>()),
      );
    });
  });
}
