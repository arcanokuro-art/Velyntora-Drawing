import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart';

/// A dialog draft owns decoded source pixels; the document changes only on Apply.
class ObjectDraft {
  ObjectDraft(
    this.image,
    this.encoded,
    this.transform, {
    this.text,
    this.newLayer = true,
    this.name = 'Imagen',
  });
  ui.Image image;
  Uint8List encoded;
  final List<double> transform;
  Map<String, dynamic>? text;
  bool newLayer;
  String name;
  static Future<ObjectDraft> decode(
    Uint8List bytes,
    int canvasWidth,
    int canvasHeight, {
    Map<String, dynamic>? retained,
    Uint8List? decoded,
    String name = 'Imagen',
  }) async {
    final buffer = await ui.ImmutableBuffer.fromUint8List(decoded ?? bytes);
    ui.ImageDescriptor? descriptor;
    ui.Codec? codec;
    try {
      descriptor = await ui.ImageDescriptor.encoded(buffer);
      if (descriptor.width > 6000 || descriptor.height > 6000) {
        throw StateError('La imagen supera 6000 píxeles por lado');
      }
      codec = await descriptor.instantiateCodec();
      final frame = await codec.getNextFrame();
      final image = frame.image;
      final factor = math.min(
        1.0,
        math.min(canvasWidth / image.width, canvasHeight / image.height),
      );
      return ObjectDraft(
        image,
        bytes,
        retained == null
            ? [
                0,
                0,
                image.width.toDouble(),
                image.height.toDouble(),
                canvasWidth / 2,
                canvasHeight / 2,
                image.width * factor,
                image.height * factor,
                0,
              ]
            : (retained['transform'] as List)
                  .map((n) => (n as num).toDouble())
                  .toList(),
        text: (retained?['text'] as Map?)?.cast<String, dynamic>(),
        newLayer: retained == null,
        name: name,
      );
    } finally {
      codec?.dispose();
      descriptor?.dispose();
      buffer.dispose();
    }
  }

  static Future<ObjectDraft> textDraft(
    int width,
    int height,
    Color color,
  ) async {
    final spec = <String, dynamic>{
      'content': 'Texto',
      'style': [
        32,
        color.toARGB32().toSigned(32),
        0,
        0,
        math.max(8, width - 40),
      ],
    };
    final record = ui.PictureRecorder();
    Canvas(record);
    final pic = record.endRecording();
    final seed = await pic.toImage(1, 1);
    pic.dispose();
    final draft = ObjectDraft(
      seed,
      Uint8List(0),
      [0, 0, 1, 1, width / 2, height / 2, 1, 1, 0],
      text: spec,
      name: 'Texto',
    );
    try {
      await draft.renderText();
      return draft;
    } catch (_) {
      draft.dispose();
      rethrow;
    }
  }

  Future<void> renderText() async {
    final content = text!['content'] as String;
    final style = (text!['style'] as List).cast<int>();
    if (content.trim().isEmpty ||
        utf8.encode(content).length > 16384 ||
        content.contains('\u0000')) {
      throw StateError('Escribe entre 1 y 16384 bytes de texto válido');
    }
    if (style[0] < 4 || style[0] > 6000 || style[4] < 8 || style[4] > 6000) {
      throw StateError('Tamaño de letra: 4–6000 px; ancho de texto: 8–6000 px');
    }
    final painter = TextPainter(
      text: TextSpan(
        text: content,
        style: TextStyle(
          fontSize: style[0].toDouble(),
          color: Color(style[1].toUnsigned(32)),
          fontFamily: ['sans-serif', 'serif', 'monospace'][style[2]],
          fontWeight: (style[3] & 1) != 0 ? FontWeight.bold : FontWeight.normal,
          fontStyle: (style[3] & 2) != 0 ? FontStyle.italic : FontStyle.normal,
        ),
      ),
      textDirection: TextDirection.ltr,
      textWidthBasis: TextWidthBasis.longestLine,
    );
    try {
      painter.layout(maxWidth: style[4].toDouble());
      final width = painter.width.ceil().clamp(1, 6000),
          height = painter.height.ceil();
      if (height < 1 || height > 6000) {
        throw StateError(
          'El texto supera 6000 píxeles de altura. Reduce el texto o la letra.',
        );
      }
      final recorder = ui.PictureRecorder();
      final canvas = Canvas(recorder);
      painter.paint(canvas, Offset.zero);
      final picture = recorder.endRecording();
      final next = await picture.toImage(width, height);
      picture.dispose();
      final png = await next.toByteData(format: ui.ImageByteFormat.png);
      if (png == null) {
        next.dispose();
        throw StateError('No se pudo preparar el texto');
      }
      final sx = transform[6].abs() / math.max(1, transform[2] - transform[0]);
      final sy = transform[7].abs() / math.max(1, transform[3] - transform[1]);
      transform[0] = 0;
      transform[1] = 0;
      transform[2] = width.toDouble();
      transform[3] = height.toDouble();
      transform[6] = (transform[6] < 0 ? -1 : 1) * width * sx;
      transform[7] = (transform[7] < 0 ? -1 : 1) * height * sy;
      final old = image;
      image = next;
      encoded = png.buffer.asUint8List();
      old.dispose();
    } finally {
      painter.dispose();
    }
  }

  Map<String, dynamic> get metadata => {
    'transform': transform,
    'source_width': image.width,
    'source_height': image.height,
    'new_layer': newLayer,
    'name': name,
    'text': text,
  };
  Future<Uint8List> rgba() async {
    final data = await image.toByteData(
      format: ui.ImageByteFormat.rawStraightRgba,
    );
    if (data == null) {
      throw StateError('No se pudo leer la imagen');
    }
    return data.buffer.asUint8List();
  }

  void validate() {
    final t = transform;
    if (t.any((n) => !n.isFinite || n.abs() > 1000000) ||
        t[0] < 0 ||
        t[1] < 0 ||
        t[2] <= t[0] ||
        t[3] <= t[1] ||
        t[2] > image.width ||
        t[3] > image.height ||
        t[6].abs() < 1 ||
        t[7].abs() < 1 ||
        t[6].abs() > 24000 ||
        t[7].abs() > 24000) {
      throw StateError(
        'Revisa el recorte y el tamaño: el recorte debe estar dentro de la imagen y sus dimensiones no pueden ser cero.',
      );
    }
  }

  void dispose() => image.dispose();
}
