import 'dart:convert';
import 'dart:io';
import 'package:path_provider/path_provider.dart';

/// Bounded preferences; color changes remain usable if storage is unavailable.
class ColorMemory {
  ColorMemory({this.file});
  File? file;
  final List<int> recent = [];
  final List<int> favorites = [];
  bool sessionOnly = false;
  Future<void>? _loading;
  Future<void> _writes = Future.value();
  Future<void> load() => _loading ??= _load();
  Future<void> _load() async {
    try {
      file ??= File('${(await getApplicationSupportDirectory()).path}/colors.json');
      if (!await file!.exists()) return;
      if (await file!.length() > 8192) return;
      final data = jsonDecode(await file!.readAsString());
      if (data is! Map) return;
      for (final entry in [('recent', recent, 12), ('favorites', favorites, 24)]) {
        final values = data[entry.$1];
        if (values is List) {
          entry.$2.addAll(values.whereType<int>().where((v) => v >= 0 && v <= 0xffffffff).toSet().take(entry.$3));
        }
      }
    } catch (_) { sessionOnly = true; }
  }
  Future<void> remember(int value) {
    recent.remove(value);
    recent.insert(0, value);
    if (recent.length > 12) recent.removeRange(12, recent.length);
    return _save();
  }
  Future<void> toggleFavorite(int value) {
    if (!favorites.remove(value)) {
      favorites.insert(0, value);
      if (favorites.length > 24) favorites.removeLast();
    }
    return _save();
  }
  Future<void> _save() {
    final content = jsonEncode({'recent': recent, 'favorites': favorites});
    return _writes = _writes.then((_) async {
      if (file == null) { sessionOnly = true; return; }
      try {
        await file!.parent.create(recursive: true);
        final temp = File('${file!.path}.tmp');
        await temp.writeAsString(content, flush: true);
        await temp.rename(file!.path);
      } catch (_) { sessionOnly = true; }
    });
  }
}
