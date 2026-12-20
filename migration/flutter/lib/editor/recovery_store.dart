import 'dart:io';

import 'package:path_provider/path_provider.dart';

/// App-private journal directory. A lock prevents two app windows rotating the
/// same files. Rust writes and verifies the actual document, off the UI isolate.
class RecoveryStore {
  RecoveryStore._(this.directory, this._lock);
  final Directory directory;
  final RandomAccessFile _lock;
  String get path => '${directory.path}/draft.vlyrecover';
  List<String> get candidates => [
    path,
    '${directory.path}/draft.previous.vlyrecover',
  ];
  static Future<RecoveryStore> open({Directory? directory}) async {
    final root =
        directory ??
        Directory('${(await getApplicationSupportDirectory()).path}/recovery');
    await root.create(recursive: true);
    final lock = await File('${root.path}/session.lock')
        .open(mode: FileMode.append);
    try {
      await lock.lock(FileLock.exclusive);
      return RecoveryStore._(root, lock);
    } catch (_) {
      await lock.close();
      rethrow;
    }
  }

  Future<bool> hasSnapshot() async {
    for (final path in candidates) {
      if (await File(path).exists()) return true;
    }
    return false;
  }

  Future<void> clear() async {
    for (final name in [...candidates, '$path.tmp']) {
      final file = File(name);
      if (await file.exists()) await file.delete();
    }
  }

  Future<void> close() async {
    try {
      await _lock.unlock();
    } finally {
      await _lock.close();
    }
  }
}
