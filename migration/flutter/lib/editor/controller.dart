import 'dart:async';
import 'dart:isolate';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart';

import '../engine/worker.dart';

class EditorController extends ChangeNotifier {
  EditorController(this.engine);
  final EngineWorker engine;
  int handle = 0, width = 1200, height = 900;
  String title = 'Sin título', tool = 'Pincel';
  Color color = const Color(0xff000000);
  double size = 8, opacity = 1, tolerance = 0;
  int active = 0;
  List<Map<String, dynamic>> layers = [];
  bool canUndo = false, canRedo = false, dirty = false;
  String? error;
  ui.Image? image;
  Timer? _timer;
  bool _rendering = false, _requested = false, _disposed = false;
  Future<Map<String, dynamic>> command(
    String op, [
    Map<String, dynamic> args = const {},
  ]) async {
    try {
      final result = await engine.command({
        'op': op,
        'handle': handle,
        ...args,
      });
      if (result.containsKey('layers')) {
        layers = (result['layers'] as List).cast<Map<String, dynamic>>();
        active = result['active'] as int;
        canUndo = result['undo'] as bool;
        canRedo = result['redo'] as bool;
      }
      error = null;
      if (!_disposed) notifyListeners();
      return result;
    } catch (e) {
      error = e.toString();
      if (!_disposed) notifyListeners();
      rethrow;
    }
  }

  Future<void> create(int w, int h) async {
    final r = await engine.command({'op': 'new', 'width': w, 'height': h});
    if (handle != 0) await engine.command({'op': 'close', 'handle': handle});
    handle = r['handle'] as int;
    width = w;
    height = h;
    title = 'Sin título';
    dirty = false;
    await command('info');
    await refresh();
  }

  Future<void> open(Uint8List bytes, String name) async {
    final h = await engine.request('load', {
      'bytes': TransferableTypedData.fromList([bytes]),
    }) as int;
    if (handle != 0) await engine.command({'op': 'close', 'handle': handle});
    handle = h;
    final info = await command('info');
    width = info['width'] as int;
    height = info['height'] as int;
    title = name;
    dirty = false;
    await refresh();
  }

  Future<void> importImage(Uint8List bytes, String name) async {
    final codec = await ui.instantiateImageCodec(bytes);
    final frame = await codec.getNextFrame();
    codec.dispose();
    try {
      if (frame.image.width > 6000 || frame.image.height > 6000) {
        throw StateError('La imagen supera el límite de 6000 píxeles por lado');
      }
      final rgba = await frame.image.toByteData(
        format: ui.ImageByteFormat.rawStraightRgba,
      );
      if (rgba == null) throw StateError('No se pudo leer la imagen');
      await create(frame.image.width, frame.image.height);
      await engine.request('import', {
        'handle': handle,
        'bytes': TransferableTypedData.fromList([rgba.buffer.asUint8List()]),
      });
      title = name;
      dirty = true;
      await command('info');
      await refresh();
    } finally {
      frame.image.dispose();
    }
  }

  Future<Uint8List> save() => engine.bytes('save', {'handle': handle});
  Future<Uint8List> png() async {
    final data = await engine.bytes('render', {
      'handle': handle,
      'width': width,
      'height': height,
      'full': true,
    });
    final bitmap = await _decode(data, width, height);
    try {
      final png = await bitmap.toByteData(format: ui.ImageByteFormat.png);
      if (png == null) throw StateError('No se pudo exportar');
      return png.buffer.asUint8List();
    } finally {
      bitmap.dispose();
    }
  }

  void saved(String name) {
    title = name;
    dirty = false;
    notifyListeners();
  }

  Future<void> edit(String op, [Map<String, dynamic> args = const {}]) async {
    await command(op, args);
    dirty = true;
    scheduleFrame();
  }

  Future<void> layer(String action, int index, [Object? value]) =>
      edit('layer', {'action': action, 'index': index, 'value': value});
  void settings({String? selected, Color? ink, double? width, double? alpha}) {
    tool = selected ?? tool;
    color = ink ?? color;
    size = width ?? size;
    opacity = alpha ?? opacity;
    notifyListeners();
  }

  Future<void> stroke(Offset a, Offset b, double pressure) => edit('stroke', {
    'x0': a.dx,
    'y0': a.dy,
    'x1': b.dx,
    'y1': b.dy,
    'size': tool == 'Lápiz' ? 1 : size * pressure.clamp(0.1, 1.0),
    'color': color.toARGB32(),
    'opacity': opacity,
    'eraser': tool == 'Borrador',
    'hard': tool == 'Lápiz',
  });
  void scheduleFrame() {
    _requested = true;
    _timer ??= Timer(const Duration(milliseconds: 24), () {
      _timer = null;
      unawaited(refresh());
    });
  }

  Future<void> refresh() async {
    if (_rendering) {
      _requested = true;
      return;
    }
    _rendering = true;
    _requested = false;
    try {
      final scale = (1536 / width).clamp(0.0, 1.0).clamp(0.0, 1536 / height);
      final w = (width * scale).round().clamp(1, 1536),
          h = (height * scale).round().clamp(1, 1536);
      final data = await engine.bytes('render', {
        'handle': handle,
        'width': w,
        'height': h,
      });
      final next = await _decode(data, w, h);
      if (_disposed) {
        next.dispose();
        return;
      }
      final old = image;
      image = next;
      notifyListeners();
      old?.dispose();
    } catch (e) {
      error = e.toString();
      if (!_disposed) notifyListeners();
    } finally {
      _rendering = false;
      if (_requested && !_disposed) scheduleFrame();
    }
  }

  static Future<ui.Image> _decode(Uint8List rgba, int w, int h) {
    final c = Completer<ui.Image>();
    ui.decodeImageFromPixels(rgba, w, h, ui.PixelFormat.rgba8888, c.complete);
    return c.future;
  }

  @override
  void dispose() {
    _disposed = true;
    _timer?.cancel();
    image?.dispose();
    engine.dispose();
    super.dispose();
  }
}
