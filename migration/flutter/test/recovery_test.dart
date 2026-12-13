import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:velyntora_drawing/editor/controller.dart';
import 'package:velyntora_drawing/editor/recovery_store.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  testWidgets(
    'recovery falls back to previous copy and preserves editable curves',
    (tester) async {
      await tester.runAsync(() async {
        final directory = await Directory.systemTemp.createTemp(
          'velyntora-recovery-',
        );
        final c = EditorController(await EngineWorker.start());
        EditorController? restored;
        try {
          await c.create(64, 64);
          final store = await RecoveryStore.open(directory: directory);
          expect(await c.initializeRecovery(store: store), isFalse);
          c.startRecovery();
          await c.command('begin');
          await c.stroke(const Offset(2, 2), const Offset(30, 30), 1);
          await c.command('end');
          await c.curveAction('down', point: const Offset(2, 40));
          await c.curveAction('up', point: const Offset(50, 50));
          final original = await c.engine.bytes('save', {'handle': c.handle});
          await c.checkpointNow();
          expect(c.recoveryError, isNull);
          await c.command('begin');
          await c.stroke(const Offset(0, 60), const Offset(63, 60), 1);
          await c.command('end');
          await c.checkpointNow();
          await File(store.path).writeAsBytes([1, 2, 3], flush: true);
          c.dispose();
          await c.closed;
          restored = EditorController(await EngineWorker.start());
          await restored.create(64, 64);
          final reopened = await RecoveryStore.open(directory: directory);
          expect(await restored.initializeRecovery(store: reopened), isTrue);
          await restored.restoreRecovery();
          expect(restored.dirty, isTrue);
          expect(restored.hasCurve, isTrue);
          expect(restored.tool, 'Línea/curva');
          expect(
            await restored.engine.bytes('save', {'handle': restored.handle}),
            original,
          );
          await restored.clearRecovery();
          expect(await reopened.hasSnapshot(), isFalse);
        } finally {
          c.dispose();
          await c.closed;
          restored?.dispose();
          if (restored != null) await restored.closed;
          await directory.delete(recursive: true);
        }
      });
    },
  );
  testWidgets('saving an older snapshot does not clear newer dirty edits', (
    tester,
  ) async {
    await tester.runAsync(() async {
      final c = EditorController(await EngineWorker.start());
      try {
        await c.create(32, 32);
        await c.save();
        final epoch = c.lastSavedSnapshotEpoch;
        await c.command('begin');
        await c.stroke(const Offset(1, 1), const Offset(10, 10), 1);
        await c.command('end');
        expect(c.dirty, isTrue);
        c.saved('older.vlycore', epoch: epoch);
        expect(c.dirty, isTrue);
        await c.save();
        c.saved('current.vlycore', epoch: c.lastSavedSnapshotEpoch);
        expect(c.dirty, isFalse);
      } finally {
        c.dispose();
        await c.closed;
      }
    });
  });
}
