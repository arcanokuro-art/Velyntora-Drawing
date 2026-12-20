import 'dart:typed_data';

import 'package:printing/printing.dart';

import 'controller.dart';

/// Rust composes the PDF; the plugin only opens the native print dialog.
Future<bool> printDocument(EditorController c) async {
  await c.finishCurve();
  final handle = c.handle;
  return Printing.layoutPdf(
    name: c.title,
    onLayout: (format) async {
      if (c.handle != handle) {
        throw StateError('El documento cambió durante la impresión');
      }
      final margins = [
        format.marginLeft,
        format.marginRight,
        format.marginTop,
        format.marginBottom,
        18.0,
      ];
      final margin = margins.reduce((a, b) => a > b ? a : b);
      final Uint8List bytes = await c.engine.bytes('printPdf', {
        'handle': handle,
        'page_width': format.width,
        'page_height': format.height,
        'margin': margin,
      });
      return bytes;
    },
  );
}
