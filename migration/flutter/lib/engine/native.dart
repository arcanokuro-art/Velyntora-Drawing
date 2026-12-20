import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

/// This object belongs exclusively to the engine worker isolate.
class NativeEngine {
  NativeEngine() : library = _open();
  final DynamicLibrary library;
  final Set<int> _owned = {};
  static DynamicLibrary _open() {
    final override = Platform.environment['VELYNTORA_ENGINE'];
    if (override != null) return DynamicLibrary.open(override);
    if (Platform.isIOS) return DynamicLibrary.process();
    final name = Platform.isWindows
        ? 'velyntora_engine.dll'
        : Platform.isMacOS
        ? 'libvelyntora_engine.dylib'
        : 'libvelyntora_engine.so';
    if (Platform.isAndroid) return DynamicLibrary.open(name);
    final root = File(Platform.resolvedExecutable).parent.path;
    final candidates = [
      '$root/lib/$name',
      '$root/$name',
      '$root/../Frameworks/$name',
      '../native/target/release/$name',
    ];
    for (final path in candidates) {
      if (File(path).existsSync()) return DynamicLibrary.open(path);
    }
    return DynamicLibrary.open(name);
  }

  late final _call = library
      .lookupFunction<
        Pointer<Utf8> Function(Pointer<Utf8>),
        Pointer<Utf8> Function(Pointer<Utf8>)
      >('vly_call');
  late final _free = library
      .lookupFunction<
        Void Function(Pointer<Utf8>),
        void Function(Pointer<Utf8>)
      >('vly_free');
  late final _lastError = library.lookupFunction<
      Pointer<Utf8> Function(), Pointer<Utf8> Function()>('vly_last_error');
  StateError _failure(String fallback) {
    final text = _lastError();
    try {
      final detail = text.toDartString();
      return StateError(detail.isEmpty ? fallback : detail);
    } finally {
      _free(text);
    }
  }
  late final _render = library
      .lookupFunction<
        Uint64 Function(Uint64, Pointer<Uint8>, Size, Size),
        int Function(int, Pointer<Uint8>, int, int)
      >('vly_preview');
  late final _aiRender = library
      .lookupFunction<
        Uint64 Function(Uint64, Pointer<Uint8>, Size, Size),
        int Function(int, Pointer<Uint8>, int, int)
      >('vly_ai_preview');
  Uint8List aiPreview(int handle, int width, int height) {
    if (width < 1 || height < 1 || width > 1536 || height > 1536) {
      throw StateError('Vista previa de IA inválida');
    }
    final output = calloc<Uint8>(width * height * 4);
    try {
      if (_aiRender(handle, output, width, height) == 0) {
        throw _failure('Resultado de IA no disponible');
      }
      return Uint8List.fromList(output.asTypedList(width * height * 4));
    } finally {
      calloc.free(output);
    }
  }

  late final _activeLayerRender = library.lookupFunction<
      Uint64 Function(Uint64, Pointer<Uint8>, Size, Size),
      int Function(int, Pointer<Uint8>, int, int)>('vly_active_layer_preview');
  Uint8List activeLayerPreview(int handle, int width, int height) {
    if (width<1 || height<1 || width>1536 || height>1536) throw StateError('Vista previa de capa inválida');
    final output=calloc<Uint8>(width*height*4);
    try {
      if (_activeLayerRender(handle,output,width,height)==0) throw _failure('Capa no disponible');
      return Uint8List.fromList(output.asTypedList(width*height*4));
    } finally { calloc.free(output); }
  }

  late final _fullRender = library
      .lookupFunction<
        Uint64 Function(Uint64, Pointer<Uint8>, Size),
        int Function(int, Pointer<Uint8>, int)
      >('vly_render');
  late final _load = library
      .lookupFunction<
        Uint64 Function(Pointer<Uint8>, Size),
        int Function(Pointer<Uint8>, int)
      >('vly_load');
  late final _save = library
      .lookupFunction<
        Size Function(Uint64, Pointer<Uint8>, Size),
        int Function(int, Pointer<Uint8>, int)
      >('vly_save');
  late final _import = library
      .lookupFunction<
        Int32 Function(Uint64, Pointer<Uint8>, Size),
        int Function(int, Pointer<Uint8>, int)
      >('vly_import');
  late final _objectApply = library
      .lookupFunction<
        Int32 Function(Uint64, Pointer<Uint8>, Size),
        int Function(int, Pointer<Uint8>, int)
      >('vly_object_apply');
  late final _objectSource = library
      .lookupFunction<
        Size Function(Uint64, Size, Pointer<Uint8>, Size),
        int Function(int, int, Pointer<Uint8>, int)
      >('vly_object_source');
  void applyObject(int handle, Uint8List packet) {
    final input = calloc<Uint8>(packet.length);
    try {
      input.asTypedList(packet.length).setAll(0, packet);
      if (_objectApply(handle, input, packet.length) != 1) {
        throw _failure(
          'No se pudo aplicar el objeto. Revisa sus dimensiones, recorte y contenido.',
        );
      }
    } finally {
      calloc.free(input);
    }
  }

  Uint8List objectSource(int handle, int index) {
    final len = _objectSource(handle, index, nullptr, 0);
    if (len == 0 || len > 256 * 1024 * 1024) {
      throw _failure('Esta capa no tiene una imagen de origen editable');
    }
    final output = calloc<Uint8>(len);
    try {
      if (_objectSource(handle, index, output, len) != len) {
        throw _failure('La imagen de origen cambió');
      }
      return Uint8List.fromList(output.asTypedList(len));
    } finally {
      calloc.free(output);
    }
  }

  late final _loadImage = library
      .lookupFunction<
        Uint64 Function(Pointer<Uint8>, Size, Int32),
        int Function(Pointer<Uint8>, int, int)
      >('vly_load_image');
  late final _export = library
      .lookupFunction<
        Size Function(Uint64, Uint32, Pointer<Uint8>, Size),
        int Function(int, int, Pointer<Uint8>, int)
      >('vly_export');
  int loadImage(Uint8List bytes, {int hint = -1}) {
    final input = calloc<Uint8>(bytes.length);
    try {
      input.asTypedList(bytes.length).setAll(0, bytes);
      final h = _loadImage(input, bytes.length, hint);
      if (h == 0) {
        throw _failure(
          'No se pudo abrir la imagen. Revisa el formato y el límite de 6000 píxeles por lado.',
        );
      }
      _owned.add(h);
      return h;
    } finally {
      calloc.free(input);
    }
  }

  Uint8List decodeImage(Uint8List bytes, {int hint = -1}) {
    final h = loadImage(bytes, hint: hint);
    try {
      return export(h, 0);
    } finally {
      command({'op': 'close', 'handle': h});
    }
  }

  Uint8List export(int handle, int kind) {
    final n = _export(handle, kind, nullptr, 0);
    if (n == 0 || n > 512 * 1024 * 1024) {
      throw _failure('No se pudo exportar el documento');
    }
    Pointer<Uint8> output = nullptr;
    try {
      output = calloc<Uint8>(n);
      if (_export(handle, kind, output, n) != n) {
        throw _failure('No se pudo completar la exportación');
      }
      return Uint8List.fromList(output.asTypedList(n));
    } finally {
      if (output != nullptr) calloc.free(output);
      command({'op': 'discard_export', 'handle': handle});
    }
  }

  Map<String, dynamic> command(Map<String, dynamic> command) {
    final input = jsonEncode(command).toNativeUtf8();
    Pointer<Utf8> result = nullptr;
    try {
      result = _call(input);
      final response =
          jsonDecode(result.toDartString()) as Map<String, dynamic>;
      if (response['ok'] != true) throw _failure(response['error'] as String);
      final data = response['data'] as Map<String, dynamic>;
      if (command['op'] == 'new' || command['op'] == 'recover') {
        _owned.add(data['handle'] as int);
      }
      if (command['op'] == 'close') {
        _owned.remove(command['handle']);
      }
      return data;
    } finally {
      calloc.free(input);
      if (result != nullptr) _free(result);
    }
  }

  Uint8List render(int handle, int width, int height, {bool full = false}) {
    final n = width * height * 4;
    final output = calloc<Uint8>(n);
    try {
      final revision = full
          ? _fullRender(handle, output, n)
          : _render(handle, output, width, height);
      if (revision == 0) throw _failure('No se pudo renderizar el lienzo');
      return Uint8List.fromList(output.asTypedList(n));
    } finally {
      calloc.free(output);
    }
  }

  Uint8List save(int handle) {
    final n = _save(handle, nullptr, 0);
    if (n == 0 || n > 512 * 1024 * 1024) {
      throw _failure('Proyecto demasiado grande');
    }
    final output = calloc<Uint8>(n);
    try {
      if (_save(handle, output, n) != n) throw _failure('No se pudo guardar');
      return Uint8List.fromList(output.asTypedList(n));
    } finally {
      calloc.free(output);
    }
  }

  int load(Uint8List bytes) {
    final input = calloc<Uint8>(bytes.length);
    try {
      input.asTypedList(bytes.length).setAll(0, bytes);
      final h = _load(input, bytes.length);
      if (h == 0) {
        throw _failure(
          'Proyecto inválido, incompleto o demasiado grande. ORA admite hasta 32 capas rasterizadas y 256 MiB de memoria de capas; los grupos no se admiten.',
        );
      }
      _owned.add(h);
      return h;
    } finally {
      calloc.free(input);
    }
  }

  void dispose() {
    for (final handle in _owned.toList()) {
      command({'op': 'close', 'handle': handle});
    }
  }

  void importPixels(int handle, Uint8List bytes) {
    final input = calloc<Uint8>(bytes.length);
    try {
      input.asTypedList(bytes.length).setAll(0, bytes);
      if (_import(handle, input, bytes.length) != 1) {
        throw _failure('No se pudo importar la imagen');
      }
    } finally {
      calloc.free(input);
    }
  }
}
