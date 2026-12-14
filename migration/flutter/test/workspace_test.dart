import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/services.dart';
import 'package:flutter/gestures.dart';

import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:velyntora_drawing/editor/controller.dart';
import 'package:velyntora_drawing/editor/canvas.dart';
import 'package:velyntora_drawing/editor/workspace.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  setUpAll(() async {
    final root = Platform.environment['FLUTTER_ROOT'];
    if (root == null) return;
    for (final font in [
      ('Roboto', 'Roboto-Regular.ttf'),
      ('MaterialIcons', 'MaterialIcons-Regular.otf'),
    ]) {
      final loader = FontLoader(font.$1);
      loader.addFont(
        Future.value(
          ByteData.sublistView(
            File('$root/bin/cache/artifacts/material_fonts/${font.$2}')
                .readAsBytesSync(),
          ),
        ),
      );
      await loader.load();
    }
  });
  testWidgets(
    'large-screen editor uses the real Rust engine and has no layout overflow',
    (tester) async {
      tester.view.physicalSize = const Size(1440, 960);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      final key = GlobalKey();
      late EditorController c;
      await tester.runAsync(() async {
        c = EditorController(await EngineWorker.start());
        await c.create(1200, 900);
      });
      await tester.pumpWidget(
        MaterialApp(
          theme: ThemeData.dark().copyWith(
            textTheme: ThemeData.dark().textTheme.apply(fontFamily: "Roboto"),
          ),
          home: RepaintBoundary(
            key: key,
            child: Workspace(controller: c),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Herramientas'), findsOneWidget);
      expect(find.text('Capas'), findsAtLeastNWidgets(1));
      expect(find.text('Pincel'), findsAtLeastNWidgets(1));
      expect(tester.takeException(), isNull);
      // Exercise native rendering through a pen gesture on the actual canvas.
      await tester.runAsync(() async {
        await c.command('begin');
        await c.stroke(const Offset(300, 300), const Offset(750, 600), 1);
        await c.command('end');
        await c.refresh();
      });
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.runAsync(() async {
        final boundary =
            key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
        final image = await boundary.toImage();
        final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
        image.dispose();
        Directory('build/review').createSync(recursive: true);
        File('build/review/tablet-workspace.png')
            .writeAsBytesSync(bytes!.buffer.asUint8List());
      });
      await tester.pumpWidget(const SizedBox());
      c.dispose();
    },
  );
  testWidgets(
    'middle mouse pans the view without painting or adding document edits',
    (tester) async {
      tester.view.physicalSize = const Size(1440, 960);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      late EditorController c;
      late List<int> before;
      await tester.runAsync(() async {
        c = EditorController(await EngineWorker.start());
        await c.create(320, 240);
        before = await c.save();
      });
      await tester.pumpWidget(
        MaterialApp(
          theme: ThemeData.dark(),
          home: Workspace(controller: c),
        ),
      );
      await tester.pumpAndSettle();
      final gesture = await tester.startGesture(
        tester.getCenter(find.byType(DrawingCanvas)),
        kind: ui.PointerDeviceKind.mouse,
        buttons: kMiddleMouseButton,
      );
      await gesture.moveBy(const Offset(80, 40));
      await tester.pump();
      await gesture.up();
      await tester.runAsync(() async {
        await c.command('info');
        expect(await c.save(), before);
        expect(c.canUndo, isFalse);
      });
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
      await tester.runAsync(() async {
        c.dispose();
        await c.closed;
      });
    },
  );
  testWidgets(
    'narrow window remains usable while dedicated phone design is deferred',
    (tester) async {
      tester.view.physicalSize = const Size(430, 800);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      late EditorController c;
      await tester.runAsync(() async {
        c = EditorController(await EngineWorker.start());
        await c.create(400, 400);
      });
      await tester.pumpWidget(
        MaterialApp(
          theme: ThemeData.dark().copyWith(
            textTheme: ThemeData.dark().textTheme.apply(fontFamily: "Roboto"),
          ),
          home: Workspace(controller: c),
        ),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
      c.dispose();
    },
  );
}
