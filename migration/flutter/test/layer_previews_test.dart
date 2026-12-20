import 'package:flutter_test/flutter_test.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  test('layer previews sample each source without modifying the document; reorder undoes atomically', () async {
    final engine = await EngineWorker.start();
    addTearDown(engine.close);
    final h = (await engine.command({
      'op': 'new',
      'width': 24,
      'height': 16,
    }))['handle'];
    Future<Map<String, dynamic>> call(
      String op, [
      Map<String, dynamic> args = const {},
    ]) => engine.command({'op': op, 'handle': h, ...args});
    await call('layer', {'action': 'add', 'index': 0});
    final before = await engine.bytes('save', {'handle': h});
    final bottom = await call('layer_thumbnail', {'index': 0, 'side': 64});
    final top = await call('layer_thumbnail', {'index': 1, 'side': 64});
    expect((bottom['pixels'] as List).toSet(), {0xffffffff});
    expect((top['pixels'] as List).toSet(), {0});
    expect(
      (top['width'] as int) * (top['height'] as int),
      lessThanOrEqualTo(4096),
    );
    expect(await engine.bytes('save', {'handle': h}), before);
    final reordered = await call('layer', {
      'action': 'reorder',
      'index': 0,
      'value': 1,
    });
    expect((reordered['layers'] as List).last['name'], 'Fondo');
    await call('undo');
    expect(await engine.bytes('save', {'handle': h}), before);
    await expectLater(
      call('layer', {'action': 'reorder', 'index': 0, 'value': 99}),
      throwsA(isA<StateError>()),
    );
    expect(await engine.bytes('save', {'handle': h}), before);
  });
}
