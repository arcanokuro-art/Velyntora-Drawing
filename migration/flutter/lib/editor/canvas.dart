import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';

import 'controller.dart';

class DrawingCanvas extends StatefulWidget {
  const DrawingCanvas({super.key, required this.controller});
  final EditorController controller;
  @override
  State<DrawingCanvas> createState() => _DrawingCanvasState();
}

class _DrawingCanvasState extends State<DrawingCanvas> {
  Offset pan = Offset.zero;
  double zoom = 1;
  Offset? previous, start;
  Rect bounds = Rect.zero;
  int? drawingPointer;
  EditorController get c => widget.controller;
  Offset doc(Offset local) => Offset(
    (local.dx - bounds.left) / bounds.width * c.width,
    (local.dy - bounds.top) / bounds.height * c.height,
  );
  Future<void> guard(Future<void> future) async {
    try {
      await future;
    } catch (_) {}
  }

  void down(PointerDownEvent e) {
    if (drawingPointer != null) return;
    if (c.tool == 'Desplazar' || e.buttons == kMiddleMouseButton) {
      previous = e.localPosition;
      drawingPointer = e.pointer;
      return;
    }
    if (!bounds.contains(e.localPosition)) return;
    final p = doc(e.localPosition);
    start = p;
    previous = p;
    drawingPointer = e.pointer;
    if (c.tool == 'Cuentagotas') {
      unawaited(() async {
        try {
          final r = await c.command('pick', {'x': p.dx, 'y': p.dy});
          c.settings(ink: Color(r['color'] as int));
        } catch (_) {}
      }());
      drawingPointer = null;
      return;
    }
    if (c.tool == 'Cubeta') {
      unawaited(
        guard(
          c.edit('bucket', {
            'x': p.dx,
            'y': p.dy,
            'color': c.color.toARGB32(),
            'tolerance': c.tolerance,
          }),
        ),
      );
      drawingPointer = null;
      return;
    }
    unawaited(guard(c.command('begin')));
    if (['Pincel', 'Lápiz', 'Borrador'].contains(c.tool)) {
      unawaited(guard(c.stroke(p, p, pressure(e))));
    }
  }

  double pressure(PointerEvent e) =>
      e.kind == ui.PointerDeviceKind.stylus && e.pressureMax > e.pressureMin
      ? ((e.pressure - e.pressureMin) / (e.pressureMax - e.pressureMin)).clamp(
          0.1,
          1.0,
        )
      : 1;
  void move(PointerMoveEvent e) {
    if (drawingPointer != e.pointer || previous == null) return;
    if (c.tool == 'Desplazar' || e.buttons == kMiddleMouseButton) {
      setState(() => pan += e.localPosition - previous!);
      previous = e.localPosition;
      return;
    }
    final p = doc(e.localPosition);
    if (['Pincel', 'Lápiz', 'Borrador'].contains(c.tool)) {
      unawaited(guard(c.stroke(previous!, p, pressure(e))));
    }
    previous = p;
    setState(() {});
  }

  void up(PointerEvent e) {
    if (drawingPointer != e.pointer) return;
    if (previous != null &&
        start != null &&
        ['Línea', 'Rectángulo', 'Elipse', 'Degradado'].contains(c.tool)) {
      unawaited(
        guard(
          c.edit('shape', {
            'kind': c.tool,
            'x0': start!.dx,
            'y0': start!.dy,
            'x1': previous!.dx,
            'y1': previous!.dy,
            'size': c.size,
            'color': c.color.toARGB32(),
            'opacity': c.opacity,
          }),
        ),
      );
    }
    unawaited(guard(c.command('end')));
    c.scheduleFrame();
    drawingPointer = null;
    previous = null;
    start = null;
    setState(() {});
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, constraints) {
      final fit = math
          .min(
            (constraints.maxWidth - 48) / c.width,
            (constraints.maxHeight - 48) / c.height,
          )
          .clamp(0.01, 100.0);
      final w = c.width * fit * zoom, h = c.height * fit * zoom;
      bounds = Rect.fromLTWH(
        (constraints.maxWidth - w) / 2 + pan.dx,
        (constraints.maxHeight - h) / 2 + pan.dy,
        w,
        h,
      );
      return ClipRect(
        child: Listener(
          onPointerDown: down,
          onPointerMove: move,
          onPointerUp: up,
          onPointerCancel: (e) {
            if (e.pointer == drawingPointer) {
              unawaited(guard(c.command('cancel')));
              drawingPointer = null;
              start = null;
              previous = null;
              c.scheduleFrame();
            }
          },
          onPointerSignal: (e) {
            if (e is PointerScrollEvent) {
              setState(() {
                final old = zoom;
                zoom = (zoom * math.exp(-e.scrollDelta.dy / 500)).clamp(
                  0.1,
                  32.0,
                );
                pan =
                    (pan +
                            Offset(
                              constraints.maxWidth / 2,
                              constraints.maxHeight / 2,
                            ) -
                            e.localPosition) *
                        (zoom / old) -
                    (Offset(
                          constraints.maxWidth / 2,
                          constraints.maxHeight / 2,
                        ) -
                        e.localPosition);
              });
            }
          },
          child: Stack(
            children: [
              Positioned.fill(
                child: CustomPaint(painter: _CanvasPainter(c.image, bounds)),
              ),
              Positioned(
                bottom: 8,
                right: 8,
                child: Row(
                  children: [
                    IconButton(
                      tooltip: 'Alejar',
                      onPressed: () =>
                          setState(() => zoom = (zoom / 1.25).clamp(.1, 32.0)),
                      icon: const Icon(Icons.remove),
                    ),
                    Text('${(fit * zoom * 100).round()} %'),
                    IconButton(
                      tooltip: 'Acercar',
                      onPressed: () =>
                          setState(() => zoom = (zoom * 1.25).clamp(.1, 32.0)),
                      icon: const Icon(Icons.add),
                    ),
                    IconButton(
                      tooltip: 'Encajar lienzo',
                      onPressed: () => setState(() {
                        zoom = 1;
                        pan = Offset.zero;
                      }),
                      icon: const Icon(Icons.fit_screen),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      );
    },
  );
}

class _CanvasPainter extends CustomPainter {
  _CanvasPainter(this.image, this.bounds);
  final ui.Image? image;
  final Rect bounds;
  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawColor(const Color(0xff2b2b2b), BlendMode.src);
    canvas.save();
    canvas.clipRect(bounds);
    canvas.drawRect(bounds, Paint()..color = const Color(0xffeeeeee));
    for (double y = bounds.top; y < bounds.bottom; y += 16) {
      for (double x = bounds.left; x < bounds.right; x += 16) {
        if ((((x - bounds.left) / 16).floor() + ((y - bounds.top) / 16).floor())
            .isEven) {
          canvas.drawRect(
            Rect.fromLTWH(x, y, 16, 16),
            Paint()..color = const Color(0xffcccccc),
          );
        }
      }
    }
    if (image != null) {
      canvas.drawImageRect(
        image!,
        Rect.fromLTWH(0, 0, image!.width.toDouble(), image!.height.toDouble()),
        bounds,
        Paint()..filterQuality = FilterQuality.low,
      );
    }
    canvas.restore();
    canvas.drawRect(
      bounds,
      Paint()
        ..color = const Color(0xff555555)
        ..style = PaintingStyle.stroke,
    );
  }

  @override
  bool shouldRepaint(covariant _CanvasPainter old) =>
      old.image != image || old.bounds != bounds;
}
