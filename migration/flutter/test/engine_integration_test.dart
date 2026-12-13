import 'dart:isolate';

import 'package:flutter_test/flutter_test.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  test('Rust worker draws, saves, reloads and undoes without blocking the UI isolate', () async {
    final engine = await EngineWorker.start();
    addTearDown(engine.dispose);
    final created = await engine.command({
      'op': 'new',
      'width': 96,
      'height': 64,
    });
    final h = created['handle'] as int;
    await engine.command({'op': 'begin', 'handle': h});
    await engine.command({
      'op': 'stroke',
      'handle': h,
      'x0': 4,
      'y0': 32,
      'x1': 90,
      'y1': 32,
      'size': 8,
      'color': 0xff0080ff,
    });
    await engine.command({'op': 'end', 'handle': h});
    final image = await engine.bytes('render', {
      'handle': h,
      'width': 96,
      'height': 64,
    });
    final p = (32 * 96 + 40) * 4;
    expect(image.sublist(p, p + 4), [0, 128, 255, 255]);
    final project = await engine.bytes('save', {'handle': h});
    final restored = await engine.request('load', {
      'bytes': TransferableTypedData.fromList([project]),
    }) as int;
    final copy = await engine.bytes('render', {
      'handle': restored,
      'width': 96,
      'height': 64,
    });
    expect(copy, image);
    await engine.command({'op': 'undo', 'handle': h});
    final undone = await engine.bytes('render', {
      'handle': h,
      'width': 96,
      'height': 64,
    });
    expect(undone.sublist(p, p + 4), [255, 255, 255, 255]);
  });
  test(
    'invalid engine request returns a Dart exception instead of crashing',
    () async {
      final engine = await EngineWorker.start();
      addTearDown(engine.dispose);
      await expectLater(
        engine.command({'op': 'new', 'width': 6001, 'height': 1}),
        throwsStateError,
      );
      await expectLater(
        engine.command({'op': 'info', 'handle': 999999}),
        throwsStateError,
      );
    },
  );
}
