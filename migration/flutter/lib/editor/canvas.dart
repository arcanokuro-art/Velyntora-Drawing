import 'studio_theme.dart';

import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'controller.dart';

const selectionTools = {
  'Selección rectangular': 'rectangle',
  'Selección elíptica': 'ellipse',
  'Lazo': 'lasso',
};
const paintTools = {'Pincel', 'Lápiz', 'Borrador', 'Tampón', 'Recoloración'};
const outlineShapeTools = {'Rectángulo', 'Elipse', 'Triángulo', 'Rectángulo redondeado', 'Forma libre'};
const figureTools = {
  'Rectángulo',
  'Rectángulo relleno',
  'Elipse',
  'Elipse rellena',
  'Triángulo',
  'Triángulo relleno',
  'Rectángulo redondeado',
  'Rectángulo redondeado relleno',
  'Forma libre',
  'Forma libre rellena',
  'Degradado',
};

class DrawingCanvas extends StatefulWidget {
  const DrawingCanvas({
    super.key,
    required this.controller,
    this.showZoomControls = true,
  });
  final EditorController controller;
  final bool showZoomControls;
  @override
  State<DrawingCanvas> createState() => DrawingCanvasState();
}

class DrawingCanvasState extends State<DrawingCanvas>
    with WidgetsBindingObserver {
  Offset pan = Offset.zero;
  double zoom = 1;
  double fitScale = 1;
  void setViewPercent(double percent) => setState(() {
    zoom = (percent / 100 / fitScale).clamp(.1, 32.0);
  });
  void fitView() => setState(() {
    zoom = 1;
    pan = Offset.zero;
  });
  Offset? previous, start;
  Rect bounds = Rect.zero;
  Size viewport = Size.zero;
  int? drawingPointer;
  ui.PointerDeviceKind? activeKind;
  int lastHandle = 0;
  final Map<int, Offset> touches = {};
  bool transformingView = false;
  double gestureZoom = 1, gestureDistance = 1;
  Offset gestureCenter = Offset.zero, gesturePan = Offset.zero;
  final List<Offset> draft = [];
  Rect? cropOriginal;
  String cropHandle = 'new';
  Offset cloneOffset = Offset.zero;

  List<Offset> cropHandles(Rect r) => [r.topLeft, r.topCenter, r.topRight,
    r.centerRight, r.bottomRight, r.bottomCenter, r.bottomLeft, r.centerLeft];
  void beginCrop(Offset p) {
    cropOriginal = c.cropRect;
    cropHandle = 'new';
    final r = cropOriginal;
    if (r != null && r.width >= 1 && r.height >= 1) {
      final handles = cropHandles(r);
      for (var i = 0; i < handles.length; i++) {
        if ((handles[i] - p).distance * scale <= 12) {
          cropHandle = '$i';
          return;
        }
      }
      if (r.contains(p)) { cropHandle = 'move'; return; }
    }
    c.updateCrop(Rect.fromPoints(p, p));
  }
  void dragCrop(Offset raw) {
    final p = Offset(raw.dx.clamp(0.0, c.width.toDouble()), raw.dy.clamp(0.0, c.height.toDouble()));
    final r = cropOriginal;
    if (cropHandle == 'new' || r == null) {
      c.updateCrop(Rect.fromPoints(start!, p));
    } else if (cropHandle == 'move') {
      final d = p - start!;
      c.updateCrop(r.shift(Offset(d.dx.clamp(-r.left, c.width-r.right), d.dy.clamp(-r.top, c.height-r.bottom))));
    } else {
      final i = int.parse(cropHandle);
      var l = r.left, t = r.top, right = r.right, b = r.bottom;
      if ([0,6,7].contains(i)) l = p.dx.clamp(0.0, right-1);
      if ([0,1,2].contains(i)) t = p.dy.clamp(0.0, b-1);
      if ([2,3,4].contains(i)) right = p.dx.clamp(l+1, c.width.toDouble());
      if ([4,5,6].contains(i)) b = p.dy.clamp(t+1, c.height.toDouble());
      c.updateCrop(Rect.fromLTRB(l,t,right,b));
    }
  }
  Timer? spray;
  double lastPressure = 1;
  EditorController get c => widget.controller;
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    spray?.cancel();
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.inactive ||
        state == AppLifecycleState.paused) {
      abort();
      unawaited(c.checkpointNow());
    }
  }

  Offset doc(Offset p) => Offset(
    (p.dx - bounds.left) / bounds.width * c.width,
    (p.dy - bounds.top) / bounds.height * c.height,
  );
  double get scale => bounds.width / c.width;
  Future<void> guard(Future<void> future) async {
    try {
      await future;
    } catch (_) {}
  }

  double pressure(PointerEvent e) =>
      e.kind == ui.PointerDeviceKind.stylus && e.pressureMax > e.pressureMin
      ? ((e.pressure - e.pressureMin) / (e.pressureMax - e.pressureMin)).clamp(
          0.1,
          1.0,
        )
      : 1;
  void abort() {
    spray?.cancel();
    spray = null;
    if (drawingPointer != null) {
      if (c.tool == 'Recortar') {
        c.updateCrop(cropOriginal);
      } else if (c.tool == 'Línea/curva') {
        unawaited(guard(c.curveAction('abort')));
      } else if (c.tool == 'Mover píxeles' || c.tool == 'Mover selección') {
        unawaited(guard(c.cancelMove()));
      } else {
        unawaited(guard(c.command('cancel')));
        c.scheduleFrame();
      }
    }
    drawingPointer = null;
    start = null;
    previous = null;
    draft.clear();
    if (mounted) {
      setState(() {});
    }
  }

  void zoomAt(Offset point, double factor) {
    final old = zoom;
    zoom = (zoom * factor).clamp(.1, 32.0);
    final center = Offset(viewport.width / 2, viewport.height / 2);
    pan = (pan + center - point) * (zoom / old) - (center - point);
  }

  void down(PointerDownEvent e) {
    final pen =
        e.kind == ui.PointerDeviceKind.stylus ||
        e.kind == ui.PointerDeviceKind.invertedStylus;
    if (e.kind == ui.PointerDeviceKind.touch &&
        activeKind == ui.PointerDeviceKind.stylus &&
        drawingPointer != null) {
      return;
    }
    if (e.kind == ui.PointerDeviceKind.touch) {
      touches[e.pointer] = e.localPosition;
      if (touches.length >= 2) {
        abort();
        transformingView = true;
        final points = touches.values.take(2).toList();
        gestureCenter = (points[0] + points[1]) / 2;
        gestureDistance = (points[0] - points[1]).distance.clamp(
          1.0,
          double.infinity,
        );
        gestureZoom = zoom;
        gesturePan = pan;
        return;
      }
    }
    if (drawingPointer != null) {
      if (pen && activeKind == ui.PointerDeviceKind.touch) {
        abort();
        touches.clear();
      } else {
        return;
      }
    }
    if (c.tool == 'Zoom') {
      setState(
        () => zoomAt(
          e.localPosition,
          HardwareKeyboard.instance.isShiftPressed ||
                  e.buttons == kSecondaryMouseButton
              ? 1 / 1.25
              : 1.25,
        ),
      );
      return;
    }
    activeKind = e.kind;
    drawingPointer = e.pointer;
    if (c.tool == 'Desplazar' || e.buttons == kMiddleMouseButton) {
      start = null;
      draft.clear();
      previous = e.localPosition;
      return;
    }
    if (!bounds.contains(e.localPosition)) {
      drawingPointer = null;
      return;
    }
    final p = doc(e.localPosition);
    start = p;
    previous = p;
    draft
      ..clear()
      ..add(p);
    lastPressure = pressure(e);
    if (c.tool == 'Recortar') { beginCrop(p); setState(() {}); return; }
    if (c.tool == 'Línea/curva') {
      unawaited(
        guard(
          c.curveAction('down', point: p, radius: (12 / scale).clamp(1, 9999)),
        ),
      );
      return;
    }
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
    if (c.tool == 'Cubeta' || c.tool == 'Varita') {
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
      } else {
        unawaited(guard(c.selectRegion('wand', [p])));
      }
      drawingPointer = null;
      return;
    }
    if (c.tool == 'Tampón' &&
        (c.cloneOrigin == null || HardwareKeyboard.instance.isAltPressed)) {
      c.cloneOrigin = p;
      c.settings();
      drawingPointer = null;
      return;
    }
    cloneOffset = c.cloneOrigin == null ? Offset.zero : c.cloneOrigin! - p;
    if (paintTools.contains(c.tool)) {
      unawaited(guard(c.command('begin')));
      unawaited(guard(c.stroke(p, p, lastPressure, cloneOffset: cloneOffset)));
      if (c.tool == 'Pincel' && c.spray) {
        spray = Timer.periodic(const Duration(milliseconds: 40), (_) {
          if (drawingPointer != null && previous != null) {
            unawaited(guard(c.stroke(previous!, previous!, lastPressure)));
          }
        });
      }
    }
    setState(() {});
  }

  void move(PointerMoveEvent e) {
    if (touches.containsKey(e.pointer)) {
      touches[e.pointer] = e.localPosition;
    }
    if (transformingView && touches.length >= 2) {
      final points = touches.values.take(2).toList();
      final center = (points[0] + points[1]) / 2;
      final distance = (points[0] - points[1]).distance;
      setState(() {
        zoom = (gestureZoom * distance / gestureDistance).clamp(.1, 32.0);
        final viewportCenter = Offset(viewport.width / 2, viewport.height / 2);
        pan =
            (gesturePan + viewportCenter - gestureCenter) *
                (zoom / gestureZoom) -
            (viewportCenter - center);
      });
      return;
    }
    if (drawingPointer != e.pointer || previous == null) {
      return;
    }
    if (c.tool == 'Desplazar' || e.buttons == kMiddleMouseButton) {
      setState(() => pan += e.localPosition - previous!);
      previous = e.localPosition;
      return;
    }
    final p = doc(e.localPosition);
    lastPressure = pressure(e);
    if (c.tool == 'Recortar') { dragCrop(p); previous = p; setState(() {}); return; }
    if (c.tool == 'Línea/curva') {
      unawaited(guard(c.curveAction('move', point: p)));
    } else if (paintTools.contains(c.tool)) {
      unawaited(
        guard(c.stroke(previous!, p, lastPressure, cloneOffset: cloneOffset)),
      );
    } else if (c.tool == 'Mover píxeles' || c.tool == 'Mover selección') {
      unawaited(
        guard(c.previewMove(p - start!, pixels: c.tool == 'Mover píxeles')),
      );
    }
    if (c.tool == 'Lazo' || c.tool.startsWith('Forma libre')) {
      if (draft.isEmpty || (p - draft.last).distance * scale >= 2) {
        draft.add(p);
      }
    }
    previous = p;
    setState(() {});
  }

  void up(PointerEvent e) {
    touches.remove(e.pointer);
    if (transformingView) {
      if (touches.length < 2) {
        transformingView = false;
      }
      return;
    }
    if (drawingPointer != e.pointer) {
      return;
    }
    spray?.cancel();
    spray = null;
    final p = doc(e.localPosition);
    final a = start;
    // View-only drags never start a document transaction, including middle mouse.
    if (a == null) {
      drawingPointer = null;
      previous = null;
      draft.clear();
      setState(() {});
      return;
    }
    if (c.tool == 'Recortar') {
      dragCrop(p);
    } else if (c.tool == 'Línea/curva') {
      unawaited(guard(c.curveAction('up', point: p)));
    } else if (selectionTools.containsKey(c.tool)) {
      final points = c.tool == 'Lazo' ? [...draft, p] : [a, p];
      unawaited(guard(c.selectRegion(selectionTools[c.tool]!, points)));
    } else if (figureTools.contains(c.tool)) {
      unawaited(
        guard(
          c.edit('shape', {
            'kind': c.tool,
            'x0': a.dx,
            'y0': a.dy,
            'x1': p.dx,
            'y1': p.dy,
            'size': outlineShapeTools.contains(c.tool) ? c.shapeWidth : c.size,
            'color': c.color.toARGB32(),
            'opacity': c.opacity,
            'points': [...draft, p].map((p) => [p.dx, p.dy]).toList(),
          }),
        ),
      );
    } else if (c.tool == 'Mover píxeles' || c.tool == 'Mover selección') {
      unawaited(guard(c.finishMove()));
    } else if (paintTools.contains(c.tool)) {
      if (previous != null && p != previous) {
        unawaited(
          guard(c.stroke(previous!, p, lastPressure, cloneOffset: cloneOffset)),
        );
      }
      unawaited(guard(c.command('end')));
      c.scheduleFrame();
    }
    drawingPointer = null;
    previous = null;
    start = null;
    draft.clear();
    setState(() {});
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, constraints) {
      viewport = Size(constraints.maxWidth, constraints.maxHeight);
      if (lastHandle != c.handle) {
        lastHandle = c.handle;
        pan = Offset.zero;
        zoom = 1;
        drawingPointer = null;
        draft.clear();
        spray?.cancel();
      }
      final fit = math
          .min(
            (constraints.maxWidth - 48) / c.width,
            (constraints.maxHeight - 48) / c.height,
          )
          .clamp(.01, 100.0);
      fitScale = fit;
      final percent = fit * zoom * 100;
      if ((c.viewZoom.value - percent).abs() > .01) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted) c.viewZoom.value = percent;
        });
      }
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
            touches.remove(e.pointer);
            if (e.pointer == drawingPointer) {
              abort();
            }
            if (touches.length < 2) {
              transformingView = false;
            }
          },
          onPointerSignal: (e) {
            if (e is PointerScrollEvent) {
              setState(
                () =>
                    zoomAt(e.localPosition, math.exp(-e.scrollDelta.dy / 500)),
              );
            }
          },
          child: Stack(
            children: [
              Positioned.fill(
                child: RepaintBoundary(
                  child: CustomPaint(painter: _CanvasPainter(c, bounds)),
                ),
              ),
              Positioned.fill(
                child: IgnorePointer(
                  child: CustomPaint(
                    painter: EditorOverlay(
                      c,
                      bounds,
                      List.of(draft),
                      start,
                      previous,
                    ),
                  ),
                ),
              ),
              if (widget.showZoomControls)
                Positioned(
                  bottom: 8,
                  right: 8,
                  child: Material(
                    color: StudioTheme.panel,
                    borderRadius: BorderRadius.circular(8),
                    child: Row(
                      children: [
                        IconButton(
                          tooltip: 'Alejar',
                          onPressed: () => setState(
                            () => zoomAt(
                              Offset(viewport.width / 2, viewport.height / 2),
                              1 / 1.25,
                            ),
                          ),
                          icon: const Icon(Icons.remove),
                        ),
                        Text('${(fit * zoom * 100).round()} %'),
                        IconButton(
                          tooltip: 'Acercar',
                          onPressed: () => setState(
                            () => zoomAt(
                              Offset(viewport.width / 2, viewport.height / 2),
                              1.25,
                            ),
                          ),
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
                ),
            ],
          ),
        ),
      );
    },
  );
}

class _CanvasPainter extends CustomPainter {
  _CanvasPainter(this.controller, this.bounds)
      : super(repaint: controller.rasterChanges);
  final EditorController controller;
  final Rect bounds;
  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawColor(StudioTheme.canvasSurround, BlendMode.src);
    canvas.save();
    canvas.clipRect(bounds);
    canvas.drawRect(bounds, Paint()..color = const Color(0xffeeeeee));
    final visible = bounds.intersect(Offset.zero & size);
    final left = bounds.left + ((visible.left - bounds.left) / 16).floor() * 16;
    final top = bounds.top + ((visible.top - bounds.top) / 16).floor() * 16;
    for (double y = top; y < visible.bottom; y += 16) {
      for (double x = left; x < visible.right; x += 16) {
        if ((((x - bounds.left) / 16).floor() + ((y - bounds.top) / 16).floor())
            .isEven) {
          canvas.drawRect(
            Rect.fromLTWH(x, y, 16, 16),
            Paint()..color = const Color(0xffcccccc),
          );
        }
      }
    }
    final image = controller.image;
    if (image != null) {
      canvas.drawImageRect(
        image,
        Rect.fromLTWH(0, 0, image.width.toDouble(), image.height.toDouble()),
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
      old.controller != controller || old.bounds != bounds;
}

class EditorOverlay extends CustomPainter {
  EditorOverlay(this.c, this.bounds, this.draft, this.start, this.end);
  final EditorController c;
  final Rect bounds;
  final List<Offset> draft;
  final Offset? start, end;
  Offset point(Offset p) => Offset(
    bounds.left + p.dx / c.width * bounds.width,
    bounds.top + p.dy / c.height * bounds.height,
  );
  @override
  void paint(Canvas canvas, Size size) {
    canvas.save();
    canvas.clipRect(bounds);
    if (c.tool == 'Recortar' && c.cropRect != null) {
      final r = Rect.fromPoints(point(c.cropRect!.topLeft), point(c.cropRect!.bottomRight));
      final shade = Path()..fillType = PathFillType.evenOdd..addRect(bounds)..addRect(r);
      canvas.drawPath(shade, Paint()..color = const Color(0x88000000));
      canvas.drawRect(r, Paint()..color = StudioTheme.primary..style = PaintingStyle.stroke..strokeWidth = 2);
      for (var i=1; i<3; i++) {
        final pen = Paint()..color = Colors.white.withValues(alpha: .7)..strokeWidth = 1;
        canvas.drawLine(Offset(r.left+r.width*i/3,r.top), Offset(r.left+r.width*i/3,r.bottom), pen);
        canvas.drawLine(Offset(r.left,r.top+r.height*i/3), Offset(r.right,r.top+r.height*i/3), pen);
      }
      for (final p in [r.topLeft,r.topCenter,r.topRight,r.centerRight,r.bottomRight,r.bottomCenter,r.bottomLeft,r.centerLeft]) {
        canvas.drawRect(Rect.fromCenter(center:p,width:9,height:9), Paint()..color=Colors.white);
        canvas.drawRect(Rect.fromCenter(center:p,width:9,height:9), Paint()..color=StudioTheme.primary..style=PaintingStyle.stroke);
      }
    }
    final boundary = Path();
    for (final line in c.selectionLines) {
      final a = point(Offset(line[0].toDouble(), line[1].toDouble()));
      final b = point(Offset(line[2].toDouble(), line[3].toDouble()));
      boundary.moveTo(a.dx, a.dy);
      boundary.lineTo(b.dx, b.dy);
    }
    canvas.drawPath(
      boundary,
      Paint()
        ..color = Colors.white
        ..style = PaintingStyle.stroke
        ..strokeWidth = 3,
    );
    canvas.drawPath(
      boundary,
      Paint()
        ..color = Colors.black
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1,
    );
    if (c.curveGroup != null) {
      final lines = c.curveGroup!['lines'] as List;
      for (var index = 0; index < lines.length; index++) {
        final nodes = (lines[index] as Map)['nodes'] as List;
        final path = Path();
        final first = point(
          Offset(
            (nodes[0]['x'] as num).toDouble(),
            (nodes[0]['y'] as num).toDouble(),
          ),
        );
        path.moveTo(first.dx, first.dy);
        Offset tangent(int i) {
          final last = nodes.length - 1;
          final n = nodes[i];
          final factor =
              (n['tension'] as num).toDouble() *
              (i == 0 || i == last ? 1 : i / last);
          return Offset(
            factor *
                ((nodes[math.min(last, i + 1)]['x'] as num) -
                    (nodes[math.max(0, i - 1)]['x'] as num)),
            factor *
                ((nodes[math.min(last, i + 1)]['y'] as num) -
                    (nodes[math.max(0, i - 1)]['y'] as num)),
          );
        }

        for (var i = 0; i < nodes.length - 1; i++) {
          final a = Offset(
            (nodes[i]['x'] as num).toDouble(),
            (nodes[i]['y'] as num).toDouble(),
          );
          final b = Offset(
            (nodes[i + 1]['x'] as num).toDouble(),
            (nodes[i + 1]['y'] as num).toDouble(),
          );
          final ta = point(a + tangent(i));
          final tb = point(b - tangent(i + 1));
          final ep = point(b);
          path.cubicTo(ta.dx, ta.dy, tb.dx, tb.dy, ep.dx, ep.dy);
        }
        canvas.drawPath(
          path,
          Paint()
            ..color = c.color.withValues(alpha: c.color.a * c.opacity)
            ..style = PaintingStyle.stroke
            ..strokeWidth = c.size * bounds.width / c.width
            ..strokeCap = StrokeCap.square
            ..strokeJoin = StrokeJoin.miter,
        );
        for (var i = 0; i < nodes.length; i++) {
          final p = point(
            Offset(
              (nodes[i]['x'] as num).toDouble(),
              (nodes[i]['y'] as num).toDouble(),
            ),
          );
          final selected =
              index == c.curveGroup!['active'] && i == c.curvePoint;
          final paint = Paint()
            ..color = selected ? StudioTheme.primary : Colors.white;
          if ((nodes[i]['tension'] as num) == 0) {
            canvas.drawRect(
              Rect.fromCenter(center: p, width: 9, height: 9),
              paint,
            );
          } else {
            canvas.drawCircle(p, 5, paint);
          }
          canvas.drawCircle(
            p,
            6,
            Paint()
              ..color = Colors.black
              ..style = PaintingStyle.stroke,
          );
        }
      }
    }
    if (start != null &&
        end != null &&
        (selectionTools.containsKey(c.tool) || figureTools.contains(c.tool))) {
      final a = point(start!);
      final b = point(end!);
      final path = Path();
      if (c.tool == 'Lazo' || c.tool.startsWith('Forma libre')) {
        if (draft.isNotEmpty) {
          final first = point(draft.first);
          path.moveTo(first.dx, first.dy);
          for (final p in draft.skip(1)) {
            final q = point(p);
            path.lineTo(q.dx, q.dy);
          }
          path.lineTo(b.dx, b.dy);
          path.close();
        }
      } else if (c.tool.contains('elíptica') || c.tool.startsWith('Elipse')) {
        path.addOval(Rect.fromPoints(a, b));
      } else if (c.tool.startsWith('Triángulo')) {
        final rect = Rect.fromPoints(a, b);
        path.moveTo(rect.center.dx, rect.top);
        path.lineTo(rect.right, rect.bottom);
        path.lineTo(rect.left, rect.bottom);
        path.close();
      } else {
        path.addRect(Rect.fromPoints(a, b));
      }
      canvas.drawPath(
        path,
        Paint()
          ..color = StudioTheme.primary
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.5,
      );
    }
    if (c.tool == 'Tampón' && c.cloneOrigin != null) {
      final p = point(c.cloneOrigin!);
      final paint = Paint()
        ..color = const Color(0xffffc857)
        ..strokeWidth = 1.5;
      canvas.drawCircle(p, 8, paint..style = PaintingStyle.stroke);
      canvas.drawLine(p - const Offset(12, 0), p + const Offset(12, 0), paint);
      canvas.drawLine(p - const Offset(0, 12), p + const Offset(0, 12), paint);
    }
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant EditorOverlay old) => true;
}
