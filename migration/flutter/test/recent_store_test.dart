import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:velyntora_drawing/editor/recent_store.dart';

void main() {
  test('recent snapshots survive restart, prune to eight and remove only their own copies', () async {
    final dir = await Directory.systemTemp.createTemp('velyntora-recents-');
    addTearDown(() => dir.delete(recursive: true));
    final store = await RecentStore.open(dir);
    final bytes = Uint8List.fromList(List.generate(1000, (i) => i % 256));
    for (var i = 0; i < 10; i++) {
      await store.add(bytes, 'Proyecto $i');
    }
    expect(store.entries.length, 8);
    expect(store.entries.first.title, 'Proyecto 9');
    final reopened = await RecentStore.open(dir);
    expect(reopened.entries.length, 8);
    expect(await reopened.read(reopened.entries.first), bytes);
    await reopened.remove(reopened.entries.first);
    expect(reopened.entries.length, 7);
    expect(
      (await dir.list().where((f) => f.path.endsWith('.gz')).toList()).length,
      7,
    );
  });
  test(
    'corrupt gzip and path traversal metadata cannot load an arbitrary file',
    () async {
      final dir = await Directory.systemTemp.createTemp('velyntora-recents-');
      addTearDown(() => dir.delete(recursive: true));
      final store = await RecentStore.open(dir);
      await store.add(Uint8List.fromList([1, 2, 3]), 'Test');
      final entry = store.entries.first;
      await store.file(entry).writeAsBytes([1, 2, 3]);
      await expectLater(store.read(entry), throwsStateError);
      await File('${dir.path}/index.json').writeAsString(
        jsonEncode([
          {'id': '../other', 'title': 'Bad', 'created': 0, 'bytes': 3},
        ]),
      );
      final reopened = await RecentStore.open(dir);
      expect(reopened.entries, isEmpty);
    },
  );
  test('saving the same recent title replaces its cached snapshot', () async {
    final dir = await Directory.systemTemp.createTemp('velyntora-recents-');
    addTearDown(() => dir.delete(recursive: true));
    final store = await RecentStore.open(dir);
    await store.add(Uint8List.fromList([1]), 'A');
    await store.add(Uint8List.fromList([2]), 'A');
    expect(store.entries.length, 1);
    expect(await store.read(store.entries.first), [2]);
  });
}
