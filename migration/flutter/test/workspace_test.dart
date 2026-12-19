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
import 'package:velyntora_drawing/editor/studio_theme.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  test('all existing tools remain available once in the studio groups', () {
    final grouped = toolGroups.expand((group) => group.$2).toList();
    expect(grouped.toSet().length, tools.length);
    expect(grouped.length, tools.length);
    expect(grouped.toSet(), tools.map((tool) => tool.$1).toSet());
  });
  testWidgets('brush selector shows the active name and searches the real catalogue', (tester) async {
    tester.view.physicalSize = const Size(1200, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    late EditorController c;
    await tester.runAsync(() async {
      c = EditorController(await EngineWorker.start());
      await c.create(64, 48);
    });
    await tester.pumpWidget(MaterialApp(
      theme: StudioTheme.light,
      home: Workspace(controller: c),
    ));
    await tester.pumpAndSettle();
    final preset = c.presets.first;
    final name = preset['name'] as String;
    await tester.tap(find.byKey(const Key('active-brush-selector')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('brush-search')), 'NO_MATCH_BRUSH');
    await tester.pumpAndSettle();
    expect(find.text('No hay pinceles con ese nombre.'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('brush-search')), name);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(ValueKey('brush-preset-${preset['id']}')));
    for (var i = 0; i < 50 && c.brushId != preset['id']; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pump(const Duration(milliseconds: 16));
    }
    await tester.pumpAndSettle();
    expect(c.brushId, preset['id']);
    expect(find.descendant(
      of: find.byKey(const Key('active-brush-selector')),
      matching: find.text(name),
    ), findsOneWidget);
    expect(find.text('Velyntora Drawing'), findsNothing);
    expect(tester.takeException(), isNull);
    await tester.pumpWidget(const SizedBox());
    await tester.runAsync(() async {
      c.dispose();
      await c.closed;
    });
  });

  for (final size in [
    const Size(1024, 600),
    const Size(800, 480),
    const Size(600, 960),
  ]) {
    testWidgets('studio keeps save and layers accessible at $size', (
      tester,
    ) async {
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      late EditorController c;
      await tester.runAsync(() async {
        c = EditorController(await EngineWorker.start());
        await c.create(64, 48);
      });
      await tester.pumpWidget(
        MaterialApp(
          theme: StudioTheme.light,
          home: Workspace(controller: c),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Guardar'), findsOneWidget);
      expect(tester.takeException(), isNull);
      final canvasWidth = tester.getSize(find.byType(DrawingCanvas)).width;
      await tester.tap(find.byTooltip('Mostrar u ocultar capas').first);
      await tester.pumpAndSettle();
      if (size.width >= 800) {
        expect(find.text('Capas (1)'), findsNothing);
        expect(
          tester.getSize(find.byType(DrawingCanvas)).width,
          greaterThan(canvasWidth),
        );
        await tester.tap(find.byTooltip('Mostrar u ocultar capas').first);
        await tester.pumpAndSettle();
      }
      expect(find.text('Capas (1)'), findsOneWidget);
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
      await tester.runAsync(() async {
        c.dispose();
        await c.closed;
      });
    });
  }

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
          theme: StudioTheme.light.copyWith(
            textTheme: StudioTheme.light.textTheme.apply(fontFamily: 'Roboto'),
          ),
          home: RepaintBoundary(
            key: key,
            child: Workspace(controller: c),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Dibujar'), findsOneWidget);
      expect(find.text('Editar'), findsOneWidget);
      expect(find.text('Organizar'), findsOneWidget);
      expect(find.text('Capas (1)'), findsOneWidget);
      expect(find.text('Pincel'), findsAtLeastNWidgets(1));
      expect(tester.takeException(), isNull);
      // Exercise native rendering through a pen gesture on the actual canvas.
      await tester.runAsync(() async {
        await c.command('begin');
        await c.stroke(const Offset(300, 300), const Offset(750, 600), 1);
        await c.command('end');
        await c.refresh();
        await Future<void>.delayed(const Duration(milliseconds: 400));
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
          theme: StudioTheme.light.copyWith(
            textTheme: StudioTheme.light.textTheme.apply(fontFamily: 'Roboto'),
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
