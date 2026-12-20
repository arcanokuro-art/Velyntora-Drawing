import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:path_provider/path_provider.dart';
import '../engine/worker.dart';

/// The bundled FP32 model is extracted in bounded chunks, never a 224 MB buffer.
class BackgroundModel {
  static const bytes = 224005088;
  static const name = 'birefnet-lite-fp32.onnx';
  static Future<String> install(
    EngineWorker engine, {
    required int handle,
    Directory? directory,
    void Function(double)? progress,
    bool Function()? cancelled,
  }) async {
    final root = directory ?? Directory('${(await getApplicationSupportDirectory()).path}/ai');
    await root.create(recursive: true);
    final target = File('${root.path}/$name');
    Future<bool> valid(File file) async {
      if (!await file.exists() || await file.length() != bytes) return false;
      final response = await engine.command({'op':'ai_model_check','handle':handle,'model':file.path});
      return response['valid'] == true;
    }
    if (await valid(target)) { progress?.call(1); return target.path; }
    final manifest = jsonDecode(await rootBundle.loadString('assets/background_ai/manifest.json')) as Map;
    final parts = (manifest['parts'] as List).cast<String>();
    if (manifest['bytes'] != bytes || parts.length != 27 || parts.any((p)=>!RegExp(r'^model\.part[0-9]{3}$').hasMatch(p))) {
      throw StateError('El modelo de quitar fondo está incompleto. Reinstala la aplicación.');
    }
    final temp = File('${target.path}.$pid.${DateTime.now().microsecondsSinceEpoch}.tmp');
    RandomAccessFile? output;
    try {
      output = await temp.open(mode:FileMode.write);
      var total = 0;
      for (final part in parts) {
        if (cancelled?.call() == true) throw StateError('Cancelado');
        final chunk = await rootBundle.load('assets/background_ai/$part');
        if (chunk.lengthInBytes > 8*1024*1024) throw StateError('Parte del modelo inválida');
        await output.writeFrom(chunk.buffer.asUint8List(chunk.offsetInBytes,chunk.lengthInBytes));
        total += chunk.lengthInBytes;
        progress?.call(total/bytes);
      }
      await output.flush();
      await output.close();
      output = null;
      if (cancelled?.call() == true) throw StateError('Cancelado');
      if (total != bytes || !await valid(temp)) throw StateError('El modelo de quitar fondo no pasó la verificación. Reinstala la aplicación.');
      if (Platform.isWindows && await target.exists()) await target.delete();
      await temp.rename(target.path);
      return target.path;
    } finally {
      await output?.close();
      if (await temp.exists()) await temp.delete();
    }
  }
}
