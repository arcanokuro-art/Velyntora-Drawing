import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'recovery_store.dart';
import 'recent_store.dart';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/scheduler.dart';

import '../engine/worker.dart';

class EditorController extends ChangeNotifier {
  EditorController(this.engine);
  final EngineWorker engine;
  int handle = 0, width = 1200, height = 900;
  String title = 'Sin título', tool = 'Pincel';
  Color color = const Color(0xff000000);
  double size = 8, opacity = 1, flow = 1, tolerance = 0;
  final viewZoom = ValueNotifier<double>(100);
  int active = 0, brushId = 0;
  String selectionMode = 'replace';
  int? selectionId;
  List<List<num>> selectionLines = [];
  Map<String, dynamic>? selection;
  Map<String, dynamic>? retainedObject;
  Map<String, dynamic>? curveGroup;
  int? curvePoint;
  List<Map<String, dynamic>> presets = [];
  Offset? cloneOrigin;
  bool get hasCurve => curveGroup != null;
  bool get hasSelection => selection != null;
  bool get spray =>
      presets.any((p) => p['id'] == brushId && p['spray'] == true);
  String get brushName =>
      presets
          .where((p) => p['id'] == brushId)
          .map((p) => p['name'] as String)
          .firstOrNull ??
      'Clásico';
  String? get curvePointKind {
    if (curveGroup == null || curvePoint == null) return null;
    final lines = curveGroup!['lines'] as List;
    final nodes = (lines[curveGroup!['active'] as int] as Map)['nodes'] as List;
    if (curvePoint! <= 0 || curvePoint! + 1 >= nodes.length) return null;
    return ((nodes[curvePoint!]['tension'] as num).toDouble() == 0)
        ? 'corner'
        : 'smooth';
  }

  List<Map<String, dynamic>> layers = [];
  bool canUndo = false, canRedo = false, dirty = false;
  String? error;
  String? recoveryError;
  String? historyError;
  RecentStore? recents;
  String? recentError;
  RecoveryStore? recovery;
  Timer? _recoveryTimer;
  bool _recoveryEnabled = false;
  Future<void>? _closing;
  Future<void> get closed => _closing ?? Future.value();
  Future<void> _recoveryQueue = Future.value();
  int _editEpoch = 0, _checkpointEpoch = -1;
  int? lastSavedSnapshotEpoch;
  Future<void> _queueRecovery(Future<void> Function() action) {
    final task = _recoveryQueue.then((_) => action());
    _recoveryQueue = task.catchError((Object _) {});
    return task;
  }

  Future<bool> initializeRecovery({RecoveryStore? store}) async {
    try {
      final opened = store ?? await RecoveryStore.open();
      if (_disposed) {
        await opened.close();
        return false;
      }
      recovery = opened;
      await configureHistory();
      try {
        recents = await RecentStore.open(
          Directory('${opened.directory.path}/recents'),
        );
      } catch (e) {
        recentError = e.toString();
      }
      return await opened.hasSnapshot();
    } catch (e) {
      recoveryError = e.toString();
      if (!_disposed) notifyListeners();
      return false;
    }
  }

  Future<void> rememberProject(Uint8List bytes, String name) async {
    try {
      await recents?.add(bytes, name);
      recentError = null;
    } catch (e) {
      recentError = e.toString();
    }
    if (!_disposed) notifyListeners();
  }

  Future<void> openRecent(RecentProject entry) async {
    if (recents == null) {
      throw StateError('No hay copias recientes disponibles');
    }
    await open(await recents!.read(entry), entry.title);
  }

  Future<void> configureHistory() async {
    if (recovery == null || handle == 0) return;
    try {
      await engine.command({
        'op': 'configure_history',
        'handle': handle,
        'path': '${recovery!.directory.path}/history',
        'bytes': 256 * 1024 * 1024,
      });
      historyError = null;
    } catch (e) {
      historyError = e.toString();
    }
  }

  void startRecovery() {
    _recoveryEnabled = true;
    _recoveryTimer?.cancel();
    if (recovery != null) {
      _recoveryTimer = Timer.periodic(const Duration(seconds: 45), (_) {
        unawaited(checkpointNow());
      });
    }
  }

  Future<void> clearRecovery() async {
    try {
      await _queueRecovery(() async {
        await recovery?.clear();
        _checkpointEpoch = -1;
      });
    } catch (e) {
      recoveryError = e.toString();
      if (!_disposed) notifyListeners();
    }
  }

  Future<void> checkpointNow() async {
    if (_disposed ||
        !_recoveryEnabled ||
        recovery == null ||
        (!dirty && !hasCurve)) {
      return;
    }
    final document = handle, epoch = _editEpoch;
    try {
      await _queueRecovery(() async {
        if (_disposed ||
            document != handle ||
            epoch == _checkpointEpoch ||
            (!dirty && !hasCurve)) {
          return;
        }
        final r = await engine.command({
          'op': 'checkpoint',
          'handle': document,
          'path': recovery!.path,
          'title': title,
        });
        while (true) {
          await Future<void>.delayed(const Duration(milliseconds: 150));
          final status = await engine.command({
            'op': 'checkpoint_status',
            'job': r['job'],
          });
          if (status['done'] == true) break;
        }
        _checkpointEpoch = epoch;
        recoveryError = null;
      });
    } catch (e) {
      recoveryError = e.toString();
    }
    if (!_disposed) notifyListeners();
  }

  Future<void> restoreRecovery() async {
    String? lastError;
    for (final path in recovery!.candidates) {
      try {
        final result = await engine.command({'op': 'recover', 'path': path});
        if (handle != 0) {
          await engine.command({'op': 'close', 'handle': handle});
        }
        handle = result['handle'] as int;
        await configureHistory();
        title = result['title'] as String;
        dirty = true;
        final info = await command('info');
        width = info['width'] as int;
        height = info['height'] as int;
        if (hasCurve) tool = 'Línea/curva';
        cloneOrigin = null;
        await engine.command({
          'op': 'brush_configure',
          'handle': handle,
          'id': brushId,
        });
        _checkpointEpoch = -1;
        await refresh();
        return;
      } catch (e) {
        lastError = e.toString();
      }
    }
    throw StateError('No se pudo recuperar ninguna copia. $lastError');
  }

  double shapeWidth = 3;
  Rect? cropRect;
  String _cropPreviousTool = 'Pincel';
  Timer? _errorTimer;

  static String readableError(Object value) {
    var text = value.toString();
    while (text.startsWith('Bad state: ')) {
      text = text.substring('Bad state: '.length);
    }
    return text;
  }

  void showError(Object value) {
    if (_disposed) return;
    _errorTimer?.cancel();
    error = readableError(value);
    notifyListeners();
    _errorTimer = Timer(const Duration(seconds: 6), clearError);
  }

  void clearError() {
    _errorTimer?.cancel();
    error = null;
    if (!_disposed) notifyListeners();
  }

  Future<void> startCrop() async {
    await finishCurve();
    if (tool != 'Recortar') _cropPreviousTool = tool;
    cropRect = null;
    tool = 'Recortar';
    clearError();
  }

  void updateCrop(Rect? value) {
    cropRect = value?.intersect(Rect.fromLTWH(0, 0, width.toDouble(), height.toDouble()));
    notifyListeners();
  }

  void cancelCrop() {
    cropRect = null;
    tool = _cropPreviousTool;
    clearError();
  }

  Future<void> applyCrop() async {
    final rect = cropRect;
    if (rect == null || rect.width < 1 || rect.height < 1) {
      showError('Arrastra sobre el lienzo para marcar el área que quieres recortar.');
      return;
    }
    await edit('crop_rect', {
      'left': rect.left.floor(), 'top': rect.top.floor(),
      'right': rect.right.ceil(), 'bottom': rect.bottom.ceil(),
    });
    cancelCrop();
  }

  ui.Image? image;
  final rasterChanges = ChangeNotifier();
  int? _frameCallback;
  bool _rendering = false, _requested = false, _disposed = false;
  Future<Map<String, dynamic>> command(
    String op, [
    Map<String, dynamic> args = const {},
  ]) async {
    try {
      final requestedHandle = handle;
      if (![
        'info',
        'pick',
        'selection_outline',
        'object_info',
        'brush_configure',
        'brush_catalogue',
      ].contains(op)) {
        _editEpoch++;
      }
      final result = await engine.command({
        'op': op,
        'handle': handle,
        ...args,
      });
      if (_disposed || requestedHandle != handle) return result;
      if (result.containsKey('layers')) {
        layers = (result['layers'] as List).cast<Map<String, dynamic>>();
        active = result['active'] as int;
        width = result['width'] as int;
        height = result['height'] as int;
        historyError = result['history_error'] as String?;
        retainedObject = (result['object'] as Map?)?.cast<String, dynamic>();
        canUndo = result['undo'] as bool;
        canRedo = result['redo'] as bool;
        selection = (result['selection'] as Map?)?.cast<String, dynamic>();
        final nextId = selection?['id'] as int?;
        final curve = (result['curve'] as Map?)?.cast<String, dynamic>();
        curveGroup = (curve?['group'] as Map?)?.cast<String, dynamic>();
        curvePoint = curve?['selected'] as int?;
        if (nextId != selectionId) {
          selectionId = nextId;
          selectionLines = [];
          if (nextId != null) {
            final outline = await engine.command({
              'op': 'selection_outline',
              'handle': handle,
            });
            if (selectionId == nextId) {
              selectionLines = (outline['lines'] as List)
                  .map((l) => (l as List).cast<num>())
                  .toList();
            }
          }
        }
      }
      error = null;
      // Pointer samples update pixels, not menus or layer controls. Their
      // raster is published once per frame; end/begin still publish metadata.
      if (!_disposed &&
          !const {'stroke', 'tip_stroke', 'sampled_stroke'}.contains(op)) {
        notifyListeners();
      }
      return result;
    } catch (e) {
      showError(e);
      rethrow;
    }
  }

  Future<void> create(int w, int h) async {
    final r = await engine.command({'op': 'new', 'width': w, 'height': h});
    if (handle != 0) await engine.command({'op': 'close', 'handle': handle});
    handle = r['handle'] as int;
    await configureHistory();
    width = w;
    height = h;
    await clearRecovery();
    cropRect = null;
    if (tool == 'Recortar') tool = 'Pincel';
    title = 'Sin título';
    dirty = false;
    cloneOrigin = null;
    final catalogue = await engine.command({
      'op': 'brush_catalogue',
      'handle': handle,
    });
    presets = (catalogue['presets'] as List).cast<Map<String, dynamic>>();
    await engine.command({
      'op': 'brush_configure',
      'handle': handle,
      'id': brushId,
    });
    await command('info');
    await refresh();
  }

  Future<void> open(Uint8List bytes, String name) async {
    final h = await engine.request('load', {
      'bytes': TransferableTypedData.fromList([bytes]),
    }) as int;
    if (handle != 0) await engine.command({'op': 'close', 'handle': handle});
    handle = h;
    await configureHistory();
    cropRect = null;
    if (tool == 'Recortar') tool = 'Pincel';
    cloneOrigin = null;
    await engine.command({
      'op': 'brush_configure',
      'handle': handle,
      'id': brushId,
    });
    final info = await command('info');
    width = info['width'] as int;
    height = info['height'] as int;
    await clearRecovery();
    title = name;
    dirty = name.toLowerCase().endsWith('.ora');
    if (dirty) _editEpoch++;
    if (!dirty) await rememberProject(bytes, name);
    await refresh();
  }

  Future<void> importImage(Uint8List bytes, String name) async {
    final h = await engine.request('loadImage', {
      'bytes': TransferableTypedData.fromList([bytes]),
      'hint': name.toLowerCase().endsWith('.tga') ? 4 : -1,
    }) as int;
    if (handle != 0) {
      await engine.command({'op': 'close', 'handle': handle});
    }
    handle = h;
    await configureHistory();
    cloneOrigin = null;
    await clearRecovery();
    final info = await command('info');
    width = info['width'] as int;
    height = info['height'] as int;
    title = name;
    dirty = true;
    _editEpoch++;
    await engine.command({
      'op': 'brush_configure',
      'handle': handle,
      'id': brushId,
    });
    await refresh();
  }

  Future<Uint8List> decodeImage(Uint8List bytes, {int hint = -1}) =>
      engine.bytes('decodeImage', {
        'bytes': TransferableTypedData.fromList([bytes]),
        'hint': hint,
      });
  Future<Uint8List> objectSource() =>
      engine.bytes('objectSource', {'handle': handle, 'index': active});
  Future<void> applyObject(
    Map<String, dynamic> metadata,
    Uint8List encoded,
    Uint8List rgba,
  ) async {
    await finishCurve();
    final header = Uint8List.fromList([86, 76, 89, 79, 66, 74, 1, 0]);
    final json = Uint8List.fromList(utf8.encode(jsonEncode(metadata)));
    final packet = BytesBuilder(copy: false)..add(header);
    for (final part in [json, encoded, rgba]) {
      final len = ByteData(4)..setUint32(0, part.length, Endian.little);
      packet
        ..add(len.buffer.asUint8List())
        ..add(part);
    }
    await engine.request('objectApply', {
      'handle': handle,
      'bytes': TransferableTypedData.fromList([packet.takeBytes()]),
    });
    _editEpoch++;
    dirty = true;
    await command('info');
    await refresh();
  }

  Future<Uint8List> save() async {
    await finishCurve();
    final epoch = _editEpoch;
    final bytes = await engine.bytes('save', {'handle': handle});
    lastSavedSnapshotEpoch = epoch;
    return bytes;
  }

  Future<void> finishCurve() async {
    if (hasCurve) {
      await curveAction('confirm');
    }
  }

  Future<void> curveAction(
    String action, {
    Offset? point,
    double radius = 12,
    double value = 0,
  }) async {
    final args = {
      'action': action,
      'x': point?.dx ?? 0,
      'y': point?.dy ?? 0,
      'radius': radius,
      'value': value,
      'color': color.toARGB32(),
      'size': size,
      'opacity':
          opacity * (['Pincel', 'Lápiz', 'Borrador'].contains(tool) ? flow : 1),
    };
    if (action == 'confirm') {
      await edit('curve', args);
    } else {
      await command('curve', args);
    }
  }

  Future<void> chooseBrush(int id) async {
    await finishCurve();
    await command('brush_configure', {'id': id});
    brushId = id;
    tool = 'Pincel';
    notifyListeners();
  }

  Future<void> selectRegion(String kind, List<Offset> points) async {
    await command('selection', {
      'kind': kind,
      'mode': ['all', 'none', 'invert'].contains(kind)
          ? 'replace'
          : selectionMode,
      'points': points.map((p) => [p.dx, p.dy]).toList(),
      'tolerance': tolerance,
    });
  }

  Future<Uint8List> export(String format) async {
    await finishCurve();
    const kinds = {
      'png': 0,
      'jpeg': 1,
      'webp': 2,
      'bmp': 3,
      'tga': 4,
      'ico': 5,
      'pdf': 6,
      'tiff': 7,
      'ora': 8,
      'gif': 9,
      'ppm': 10,
    };
    final kind = kinds[format];
    if (kind == null) {
      throw StateError('Formato no reconocido');
    }
    return engine.bytes('export', {'handle': handle, 'kind': kind});
  }

  Future<Uint8List> png() => export('png');

  void saved(String name, {int? epoch}) {
    title = name;
    if (epoch == null || epoch == _editEpoch) {
      dirty = false;
      unawaited(clearRecovery());
    }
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
    if (selected != null && selected != tool && hasCurve) {
      unawaited(finishCurve().catchError((Object _) {}));
    }
    if (selected != null && selected != 'Recortar') cropRect = null;
    tool = selected ?? tool;
    error = null;
    color = ink ?? color;
    size = width ?? size;
    opacity = alpha ?? opacity;
    notifyListeners();
  }

  Future<void> stroke(
    Offset a,
    Offset b,
    double pressure, {
    Offset cloneOffset = Offset.zero,
  }) {
    final args = <String, dynamic>{
      'x0': a.dx,
      'y0': a.dy,
      'x1': b.dx,
      'y1': b.dy,
      'size': tool == 'Lápiz' ? 1 : size,
      'color': color.toARGB32(),
      'opacity':
          opacity * (['Pincel', 'Lápiz', 'Borrador'].contains(tool) ? flow : 1),
      'pressure': pressure,
      'eraser': tool == 'Borrador',
      'hard': tool == 'Lápiz',
    };
    if (tool == 'Tampón' || tool == 'Recoloración') {
      return edit('sampled_stroke', {
        ...args,
        'size': size * pressure.clamp(0.1, 1.0),
        'clone': tool == 'Tampón',
        'dx': cloneOffset.dx.round(),
        'dy': cloneOffset.dy.round(),
        'tolerance': tolerance,
      });
    }
    if (tool == 'Pincel' && brushId != 0) {
      return edit('tip_stroke', args);
    }
    return edit('stroke', {
      ...args,
      'size': tool == 'Lápiz' ? 1 : size * pressure.clamp(0.1, 1.0),
    });
  }

  Future<void>? _moving;
  Map<String, dynamic>? _nextMove;
  Future<void> previewMove(Offset delta, {required bool pixels}) {
    _nextMove = {
      'dx': delta.dx.round(),
      'dy': delta.dy.round(),
      'pixels': pixels,
    };
    if (_moving != null) {
      return _moving!;
    }
    final done = Completer<void>();
    _moving = done.future;
    unawaited(() async {
      try {
        while (_nextMove != null) {
          final args = _nextMove!;
          _nextMove = null;
          await command('move_preview', args);
          scheduleFrame();
        }
        done.complete();
      } catch (e, s) {
        done.completeError(e, s);
      } finally {
        _moving = null;
      }
    }());
    return done.future;
  }

  Future<void> cancelMove() async {
    _nextMove = null;
    if (_moving != null) await _moving;
    await command('cancel');
    scheduleFrame();
  }

  Future<void> finishMove() async {
    if (_moving != null) {
      await _moving;
    }
    await command('end');
    dirty = true;
    scheduleFrame();
  }

  void scheduleFrame() {
    if (_disposed) return;
    _requested = true;
    if (_rendering || _frameCallback != null) return;
    _frameCallback = SchedulerBinding.instance.scheduleFrameCallback((_) {
      _frameCallback = null;
      if (!_disposed && _requested) unawaited(refresh());
    });
  }

  Future<void> refresh() async {
    if (_rendering) {
      _requested = true;
      return;
    }
    _rendering = true;
    _requested = false;
    final renderingHandle = handle;
    final renderingWidth = width, renderingHeight = height;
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
      if (_disposed ||
          renderingHandle != handle ||
          renderingWidth != width ||
          renderingHeight != height) {
        _requested = true;
        next.dispose();
        return;
      }
      final old = image;
      image = next;
      rasterChanges.notifyListeners();
      old?.dispose();
    } catch (e) {
      showError(e);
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

  Future<void> _release() async {
    await _recoveryQueue;
    try {
      await recovery?.close();
    } finally {
      await engine.close();
    }
  }

  @override
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _errorTimer?.cancel();
    if (_frameCallback != null) {
      SchedulerBinding.instance.cancelFrameCallbackWithId(_frameCallback!);
      _frameCallback = null;
    }
    image?.dispose();
    viewZoom.dispose();
    rasterChanges.dispose();
    _recoveryTimer?.cancel();
    _closing = _release();
    unawaited(_closing!);
    super.dispose();
  }
}
