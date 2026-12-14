import 'dart:convert';
import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';

class RecentProject {
  const RecentProject(this.id, this.title, this.created, this.bytes);
  final String id, title;
  final int created, bytes;
  Map<String, dynamic> toJson() => {
    'id': id,
    'title': title,
    'created': created,
    'bytes': bytes,
  };
}

class _BoundedBytes implements Sink<List<int>> {
  final out = BytesBuilder(copy: false);
  int size = 0;
  @override
  void add(List<int> chunk) {
    size += chunk.length;
    if (size > RecentStore.maxRaw) {
      throw StateError('La copia reciente supera 64 MiB');
    }
    out.add(chunk);
  }

  @override
  void close() {}
}

void _recentCodecEntry(List<dynamic> message) {
  final port = message[0] as SendPort;
  try {
    final input = (message[1] as TransferableTypedData)
        .materialize()
        .asUint8List();
    Uint8List result;
    if (message[2] == true) {
      final out = _BoundedBytes();
      final sink = gzip.decoder.startChunkedConversion(out);
      for (var i = 0; i < input.length; i += 16384) {
        sink.add(
          Uint8List.sublistView(input, i, (i + 16384).clamp(0, input.length)),
        );
      }
      sink.close();
      result = out.out.takeBytes();
    } else {
      result = Uint8List.fromList(gzip.encode(input));
    }
    port.send([
      true,
      TransferableTypedData.fromList([result]),
    ]);
  } catch (e) {
    port.send([false, e.toString()]);
  }
}

Future<Uint8List> _recentCodec(Uint8List bytes, {required bool decode}) async {
  final receive = ReceivePort();
  try {
    await Isolate.spawn(_recentCodecEntry, [
      receive.sendPort,
      TransferableTypedData.fromList([bytes]),
      decode,
    ]);
    final result = await receive.first as List;
    if (result[0] != true) throw StateError(result[1] as String);
    return (result[1] as TransferableTypedData).materialize().asUint8List();
  } finally {
    receive.close();
  }
}

class RecentStore {
  RecentStore._(this.directory);
  final Directory directory;
  static const maxRaw = 64 * 1024 * 1024,
      maxDisk = 128 * 1024 * 1024,
      maxEntries = 8;
  List<RecentProject> entries = [];
  Future<void> _queue = Future.value();
  int _sequence = 0;
  static final _id = RegExp(r'^project-[0-9]+-[0-9]+$');
  File file(RecentProject item) => File('${directory.path}/${item.id}.gz');
  Future<T> serial<T>(Future<T> Function() body) {
    final task = _queue.then((_) => body());
    _queue = task.then<void>((_) {}).catchError((Object _) {});
    return task;
  }

  static Future<RecentStore> open(Directory directory) async {
    await directory.create(recursive: true);
    final store = RecentStore._(directory);
    final manifest = File('${directory.path}/index.json');
    try {
      if (await manifest.exists() && await manifest.length() < 1024 * 1024) {
        final data = jsonDecode(await manifest.readAsString()) as List;
        for (final raw in data.take(maxEntries)) {
          final e = raw as Map;
          final id = e['id'] as String,
              title = e['title'] as String,
              created = e['created'] as int,
              bytes = e['bytes'] as int;
          if (_id.hasMatch(id) &&
              title.length <= 256 &&
              bytes > 0 &&
              bytes <= maxRaw) {
            final item = RecentProject(id, title, created, bytes);
            if (await store.file(item).exists() &&
                await store.file(item).length() == bytes &&
                !store.entries.any((p) => p.id == id)) {
              store.entries.add(item);
            }
          }
        }
      }
    } catch (_) {
      store.entries = [];
    }
    await store.prune();
    await store.persist();
    return store;
  }

  Future<void> persist() async {
    final tmp = File('${directory.path}/index.json.tmp');
    await tmp.writeAsString(
      jsonEncode(entries.map((e) => e.toJson()).toList()),
      flush: true,
    );
    await tmp.rename('${directory.path}/index.json');
  }

  Future<void> prune({bool deleteFiles = true}) async {
    var total = entries.fold<int>(0, (sum, e) => sum + e.bytes);
    while (entries.length > maxEntries || total > maxDisk) {
      final old = entries.removeLast();
      total -= old.bytes;
    }
    if (!deleteFiles) return;
    final keep = entries.map((e) => '${e.id}.gz').toSet();
    await for (final entity in directory.list()) {
      if (entity is File) {
        final name = entity.uri.pathSegments.last;
        if (name.endsWith('.gz') &&
            _id.hasMatch(name.substring(0, name.length - 3)) &&
            !keep.contains(name)) {
          await entity.delete();
        }
      }
    }
  }

  Future<void> add(Uint8List project, String name) => serial(() async {
    if (project.length > maxRaw) return;
    final bytes = await _recentCodec(project, decode: false);
    if (bytes.length > maxRaw) return;
    final now = DateTime.now();
    final title = name.length > 256 ? name.substring(0, 256) : name;
    final item = RecentProject(
      'project-${now.microsecondsSinceEpoch}-${++_sequence}',
      title,
      now.millisecondsSinceEpoch,
      bytes.length,
    );
    final target = file(item);
    await target.writeAsBytes(bytes, flush: true);
    final previous = entries;
    entries = [item, ...entries.where((e) => e.title != title)];
    try {
      await prune(deleteFiles: false);
      await persist();
    } catch (_) {
      entries = previous;
      if (await target.exists()) await target.delete();
      rethrow;
    }
    await prune();
  });
  Future<Uint8List> read(RecentProject entry) => serial(() async {
    if (!_id.hasMatch(entry.id)) throw StateError('Copia reciente inválida');
    final f = file(entry);
    if (await f.length() > maxRaw) {
      throw StateError('Copia reciente demasiado grande');
    }
    return _recentCodec(await f.readAsBytes(), decode: true);
  });
  Future<void> remove(RecentProject entry) => serial(() async {
    entries = entries.where((e) => e.id != entry.id).toList();
    await persist();
    if (await file(entry).exists()) await file(entry).delete();
  });
}
