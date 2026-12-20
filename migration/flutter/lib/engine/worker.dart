import 'dart:async';
import 'dart:isolate';
import 'dart:typed_data';

import 'native.dart';

class EngineWorker {
  EngineWorker._(this._port, this._receive, this._isolate);
  final SendPort _port;
  final ReceivePort _receive;
  final Isolate _isolate;
  final Map<int, Completer<Object?>> _pending = {};
  int _sequence = 0;
  bool _disposed = false;
  final Completer<void> _closed = Completer<void>();
  static Future<EngineWorker> start() async {
    final receive = ReceivePort();
    final ready = Completer<SendPort>();
    EngineWorker? worker;
    receive.listen((dynamic message) {
      final data = message as List;
      if (data[0] == 'ready') {
        ready.complete(data[1] as SendPort);
        return;
      }
      if (data[0] == 'closed') {
        worker?._receive.close();
        worker?._isolate.kill(priority: Isolate.immediate);
        worker?._closed.complete();
        return;
      }
      if (data[0] == 'failed') {
        ready.completeError(StateError(data[1] as String));
        return;
      }
      final pending = worker?._pending.remove(data[0]);
      if (data[1] == true) {
        pending?.complete(data[2]);
      } else {
        pending?.completeError(StateError(data[2] as String));
      }
    });
    final isolate = await Isolate.spawn(_entry, receive.sendPort);
    try {
      final port = await ready.future;
      worker = EngineWorker._(port, receive, isolate);
      return worker;
    } catch (_) {
      receive.close();
      isolate.kill();
      rethrow;
    }
  }

  Future<Object?> request(String operation, Map<String, dynamic> args) {
    if (_disposed) return Future.error(StateError('Motor cerrado'));
    final id = ++_sequence;
    final completer = Completer<Object?>();
    _pending[id] = completer;
    _port.send([id, operation, args]);
    return completer.future;
  }

  Future<Map<String, dynamic>> command(Map<String, dynamic> args) async =>
      (await request('command', args)) as Map<String, dynamic>;
  Future<Uint8List> bytes(String operation, Map<String, dynamic> args) async =>
      ((await request(operation, args)) as TransferableTypedData)
          .materialize()
          .asUint8List();
  Future<void> close() {
    dispose();
    return _closed.future;
  }

  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _port.send([-1, 'shutdown', <String, dynamic>{}]);
    for (final c in _pending.values) {
      c.completeError(StateError('Motor cerrado'));
    }
    _pending.clear();
    // The worker releases its native documents before acknowledging shutdown.
  }
}

void _entry(SendPort reply) {
  try {
    final engine = NativeEngine();
    // Force symbol lookup before announcing success.
    final probe = engine.command({'op': 'new', 'width': 1, 'height': 1});
    engine.command({'op': 'close', 'handle': probe['handle']});
    final receive = ReceivePort();
    reply.send(['ready', receive.sendPort]);
    receive.listen((dynamic message) {
      final data = message as List;
      final id = data[0] as int;
      final operation = data[1] as String;
      final args = data[2] as Map<String, dynamic>;
      try {
        Object? result;
        switch (operation) {
          case 'shutdown':
            engine.dispose();
            receive.close();
            reply.send(['closed']);
            return;
          case 'command':
            result = engine.command(args);
          case 'render':
            result = TransferableTypedData.fromList([
              engine.render(
                args['handle'] as int,
                args['width'] as int,
                args['height'] as int,
                full: args['full'] == true,
              ),
            ]);
          case 'activeLayerPreview':
            result=TransferableTypedData.fromList([engine.activeLayerPreview(args['handle'] as int,args['width'] as int,args['height'] as int)]);
          case 'aiPreview':
            result = TransferableTypedData.fromList([
              engine.aiPreview(
                args['handle'] as int,
                args['width'] as int,
                args['height'] as int,
              ),
            ]);
          case 'save':
            result = TransferableTypedData.fromList([
              engine.save(args['handle'] as int),
            ]);
          case 'printPdf':
            engine.command({'op': 'print_layout', ...args});
            result = TransferableTypedData.fromList([
              engine.export(args['handle'] as int, 11),
            ]);
          case 'export':
            result = TransferableTypedData.fromList([
              engine.export(args['handle'] as int, args['kind'] as int),
            ]);
          case 'decodeImage':
            result = TransferableTypedData.fromList([
              engine.decodeImage(
                (args['bytes'] as TransferableTypedData)
                    .materialize()
                    .asUint8List(),
                hint: args['hint'] as int? ?? -1,
              ),
            ]);
          case 'loadImage':
            result = engine.loadImage(
              (args['bytes'] as TransferableTypedData)
                  .materialize()
                  .asUint8List(),
              hint: args['hint'] as int? ?? -1,
            );
          case 'load':
            result = engine.load(
              (args['bytes'] as TransferableTypedData)
                  .materialize()
                  .asUint8List(),
            );
          case 'objectSource':
            result = TransferableTypedData.fromList([
              engine.objectSource(args['handle'] as int, args['index'] as int),
            ]);
          case 'objectApply':
            engine.applyObject(
              args['handle'] as int,
              (args['bytes'] as TransferableTypedData)
                  .materialize()
                  .asUint8List(),
            );
            result = true;
          case 'import':
            engine.importPixels(
              args['handle'] as int,
              (args['bytes'] as TransferableTypedData)
                  .materialize()
                  .asUint8List(),
            );
            result = true;
          default:
            throw StateError('Operación desconocida');
        }
        reply.send([id, true, result]);
      } catch (e) {
        reply.send([id, false, e.toString()]);
      }
    });
  } catch (e) {
    reply.send(['failed', e.toString()]);
  }
}
