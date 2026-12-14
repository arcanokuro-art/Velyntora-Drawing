import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:velyntora_drawing/editor/ai_dialog.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  test('mask strokes encode original document coordinates', () {
    final stroke = AiStroke(24, const Offset(12.5, 30));
    stroke.points.add(const Offset(20, 35));
    expect(stroke.toJson(), {
      'size': 24.0,
      'points': [
        [12.5, 30.0],
        [20.0, 35.0],
      ],
    });
  });
  test(
    'offline MI-GAN previews, applies and undoes through the real worker',
    () async {
      final worker = await EngineWorker.start();
      try {
        final d = await worker.command({
          'op': 'new',
          'width': 48,
          'height': 40,
        });
        final h = d['handle'];
        final before = await worker.bytes('save', {'handle': h});
        final r = await worker.command({
          'op': 'ai_start',
          'handle': h,
          'model': File('assets/remove_ai/migan_pipeline_v2.onnx')
              .absolute
              .path,
          'runtime': File('native/libonnxruntime.so').absolute.path,
          'strokes': [
            {
              'size': 8,
              'points': [
                [20, 18],
                [25, 20],
              ],
            },
          ],
        });
        final deadline = DateTime.now().add(const Duration(seconds: 90));
        while (true) {
          final status = await worker.command({
            'op': 'ai_status',
            'handle': h,
            'job': r['job'],
          });
          if (status['done'] == true) {
            expect(status['error'], isNull);
            expect(status['ready'], true);
            break;
          }
          expect(DateTime.now().isBefore(deadline), true);
          await Future<void>.delayed(const Duration(milliseconds: 50));
        }
        expect(await worker.bytes('save', {'handle': h}), before);
        final preview = await worker.bytes('aiPreview', {
          'handle': h,
          'width': 48,
          'height': 40,
        });
        expect(preview.length, 48 * 40 * 4);
        final applied = await worker.command({
          'op': 'ai_apply',
          'handle': h,
          'job': r['job'],
        });
        expect(applied['undo'], true);
        await worker.command({'op': 'undo', 'handle': h});
        expect(await worker.bytes('save', {'handle': h}), before);
      } finally {
        await worker.close();
      }
    },
    timeout: const Timeout(Duration(seconds: 120)),
  );
}
