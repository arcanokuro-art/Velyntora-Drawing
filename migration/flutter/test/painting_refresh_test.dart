import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:velyntora_drawing/editor/controller.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  testWidgets('frame requests coalesce and publish without a controls rebuild', (tester) async {
    late EditorController c;
    await tester.runAsync(() async {
      c = EditorController(await EngineWorker.start());
      await c.create(64, 48);
    });
    final published = Completer<void>();
    var frames = 0, controls = 0;
    c.rasterChanges.addListener(() {
      frames++;
      if (!published.isCompleted) published.complete();
    });
    c.addListener(() => controls++);
    try {
      for (var i = 0; i < 100; i++) {
        c.scheduleFrame();
      }
      expect(frames, 0);
      await tester.pump();
      await tester.runAsync(() => published.future.timeout(const Duration(seconds: 10)));
      expect(frames, 1);
      expect(controls, 0);
      c.scheduleFrame();
    } finally {
      await tester.runAsync(() async {
        c.dispose();
        await c.closed;
      });
    }
    await tester.pump();
    expect(tester.takeException(), isNull);
  });

  testWidgets('pointer samples preserve pixels and undo without rebuilding menus', (tester) async {
    await tester.runAsync(() async {
      final c = EditorController(await EngineWorker.start());
      try {
        await c.create(128, 64);
        final blank = await c.png();
        await c.command('begin');
        var controls = 0, rasters = 0;
        c.addListener(() => controls++);
        c.rasterChanges.addListener(() => rasters++);
        for (var x = 5; x < 105; x++) {
          await c.stroke(Offset(x.toDouble(), 32), Offset(x + 1.0, 32), 1);
        }
        expect(controls, 0, reason: '100 samples must not rebuild the side panels');
        expect(c.dirty, isTrue);
        await c.command('end');
        expect(controls, 1);
        final painted = await c.png();
        expect(painted, isNot(orderedEquals(blank)));
        await c.refresh();
        expect(rasters, 1);
        expect(controls, 1, reason: 'publishing pixels only repaints the canvas');
        expect(c.image, isNotNull);
        await c.edit('undo');
        expect(await c.png(), orderedEquals(blank), reason: 'the whole gesture remains one undo step');
        await c.edit('redo');
        expect(await c.png(), orderedEquals(painted));
      } finally {
        c.dispose();
        await c.closed;
      }
    });
    await tester.pump(); // a disposed controller must cancel queued frame work
    expect(tester.takeException(), isNull);
  });
}
