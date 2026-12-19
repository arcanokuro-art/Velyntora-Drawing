import 'dart:isolate';

import 'package:flutter_test/flutter_test.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  test('OpenRaster export and reopen through the worker preserve layers and curves apply atomically', () async {
    final engine = await EngineWorker.start();
    addTearDown(engine.close);
    final created = await engine.command({
      'op': 'new',
      'width': 24,
      'height': 16,
    });
    final h = created['handle'] as int;
    await engine.command({
      'op': 'layer',
      'handle': h,
      'action': 'add',
      'index': 0,
    });
    final tables = List.generate(5, (_) => List.generate(256, (i) => i));
    tables[0] = List.generate(256, (i) => 255 - i);
    await engine.command({
      'op': 'adjust',
      'handle': h,
      'kind': 'curves',
      'tables': tables,
    });
    final ora = await engine.bytes('export', {'handle': h, 'kind': 8});
    final restored = await engine.request('load', {
      'bytes': TransferableTypedData.fromList([ora]),
    }) as int;
    final info = await engine.command({'op': 'info', 'handle': restored});
    expect((info['layers'] as List).length, 2);
    final a = await engine.bytes('render', {
      'handle': h,
      'width': 24,
      'height': 16,
    });
    final b = await engine.bytes('render', {
      'handle': restored,
      'width': 24,
      'height': 16,
    });
    expect(a, b);
  });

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
  test('new tools travel through the real Rust FFI with masks and editable geometry', () async {
    final engine = await EngineWorker.start();
    addTearDown(engine.dispose);
    final created = await engine.command({
      'op': 'new',
      'width': 64,
      'height': 64,
    });
    final h = created['handle'] as int;
    Future<Map<String, dynamic>> call(
      String op, [
      Map<String, dynamic> args = const {},
    ]) => engine.command({'op': op, 'handle': h, ...args});
    final catalogue = await call('brush_catalogue');
    expect((catalogue['presets'] as List).length, 34);
    await call('selection', {
      'kind': 'rectangle',
      'points': [
        [16, 16],
        [48, 48],
      ],
      'mode': 'replace',
    });
    await call('brush_configure', {'id': 100});
    await call('begin');
    await call('tip_stroke', {
      'x0': 0,
      'y0': 32,
      'x1': 63,
      'y1': 32,
      'size': 20,
      'pressure': 1,
      'opacity': 1,
      'color': 0xff000000,
    });
    await call('end');
    expect((await call('pick', {'x': 8, 'y': 32}))['color'], 0xffffffff);
    expect(
      (await call('pick', {'x': 32, 'y': 32}))['color'],
      isNot(0xffffffff),
    );
    await call('adjust', {'kind': 'invert'});
    await call('effect', {'kind': 0, 'amount': 3});
    expect((await call('pick', {'x': 8, 'y': 32}))['color'], 0xffffffff);
    await call('selection', {'kind': 'none'});
    await call('curve', {'action': 'down', 'x': 4, 'y': 8});
    await call('curve', {'action': 'move', 'x': 56, 'y': 50});
    final info = await call('curve', {'action': 'up', 'x': 56, 'y': 50});
    expect((info['curve'] as Map)['group'], isNotNull);
    final confirmed = await call('curve', {
      'action': 'confirm',
      'size': 4,
      'color': 0xff0080ff,
    });
    expect((confirmed['curve'] as Map)['group'], isNull);
    final undone = await call('undo');
    expect((undone['curve'] as Map)['group'], isNotNull);
  });
  test('closing repeated workers releases their Rust documents', () async {
    for (var i = 0; i < 12; i++) {
      final engine = await EngineWorker.start();
      await engine.command({'op': 'new', 'width': 8, 'height': 8});
      await engine.close();
    }
  });
  test(
    'exports and retained raster import use the Rust codecs through FFI',
    () async {
      final engine = await EngineWorker.start();
      addTearDown(engine.close);
      final created = await engine.command({
        'op': 'new',
        'width': 32,
        'height': 24,
      });
      final h = created['handle'] as int;
      for (final kind in [0, 1, 2, 3, 4, 5, 7]) {
        final encoded = await engine.bytes('export', {
          'handle': h,
          'kind': kind,
        });
        expect(encoded, isNotEmpty);
        if (kind == 4 || kind == 7) {
          final normalized = await engine.bytes('decodeImage', {
            'bytes': TransferableTypedData.fromList([encoded]),
          });
          expect(normalized.take(8), [137, 80, 78, 71, 13, 10, 26, 10]);
        }

        final reopened = await engine.request('loadImage', {
          'bytes': TransferableTypedData.fromList([encoded]),
          'hint': kind == 4 ? 4 : -1,
        }) as int;
        final info = await engine.command({'op': 'info', 'handle': reopened});
        expect(info['width'], 32);
        expect(info['height'], 24);
        expect(info['object'], isNotNull);
        await engine.command({'op': 'close', 'handle': reopened});
      }
      final pdf = await engine.bytes('export', {'handle': h, 'kind': 6});
      expect(pdf.take(8), [37, 80, 68, 70, 45, 49, 46, 52]);
    },
  );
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
