import 'package:material_ui/material_ui.dart';
import 'package:flutter/gestures.dart';

/// Draft only: cancel never changes the document; all five tables apply together.
class ColorCurves {
  final List<List<Offset>> channels = List.generate(
    5,
    (_) => [const Offset(0, 0), const Offset(255, 255)],
  );
  List<int> table(int channel) {
    final points = channels[channel];
    var segment = 0;
    return List.generate(256, (x) {
      while (segment < points.length - 2 && x > points[segment + 1].dx) {
        segment++;
      }
      final a = points[segment], b = points[segment + 1];
      return (a.dy + (b.dy - a.dy) * (x - a.dx) / (b.dx - a.dx)).round().clamp(
        0,
        255,
      );
    });
  }

  List<List<int>> get tables => List.generate(5, table);
}

class ColorCurvesDialog extends StatefulWidget {
  const ColorCurvesDialog({super.key});
  @override
  State<ColorCurvesDialog> createState() => _ColorCurvesDialogState();
}

class _ColorCurvesDialogState extends State<ColorCurvesDialog> {
  final draft = ColorCurves();
  int channel = 0, selected = 0;
  List<Offset> get points => draft.channels[channel];
  void move(double x, double y) {
    final lo = selected == 0 ? 0.0 : points[selected - 1].dx + 1;
    final hi = selected == points.length - 1
        ? 255.0
        : points[selected + 1].dx - 1;
    final nx = selected == 0
        ? 0.0
        : selected == points.length - 1
        ? 255.0
        : x.roundToDouble().clamp(lo, hi);
    setState(
      () => points[selected] = Offset(nx, y.roundToDouble().clamp(0, 255)),
    );
  }

  void pointer(Offset local, Size size, {required bool start}) {
    final p = Offset(
      (local.dx / size.width * 255).clamp(0, 255),
      (255 - local.dy / size.height * 255).clamp(0, 255),
    );
    if (start) {
      var nearest = 0;
      var distance = double.infinity;
      for (var i = 0; i < points.length; i++) {
        final dx = (points[i].dx - p.dx) * size.width / 255;
        final dy = (points[i].dy - p.dy) * size.height / 255;
        final d = dx * dx + dy * dy;
        if (d < distance) {
          distance = d;
          nearest = i;
        }
      }
      if (distance <= 400) {
        setState(() => selected = nearest);
        return;
      }
      if (points.length >= 16) return;
      final x = p.dx.roundToDouble().clamp(1.0, 254.0);
      if (points.any((v) => (v.dx - x).abs() < 1)) return;
      setState(() {
        points.add(Offset(x, p.dy.roundToDouble()));
        points.sort((a, b) => a.dx.compareTo(b.dx));
        selected = points.indexWhere((v) => v.dx == x);
      });
    } else {
      move(p.dx, p.dy);
    }
  }

  void addPoint() {
    var i = 0;
    double gap = 0;
    for (var j = 0; j < points.length - 1; j++) {
      final n = points[j + 1].dx - points[j].dx;
      if (n > gap) {
        gap = n;
        i = j;
      }
    }
    if (gap < 2 || points.length >= 16) return;
    final x = ((points[i].dx + points[i + 1].dx) / 2).roundToDouble();
    final y = draft.table(channel)[x.toInt()].toDouble();
    setState(() {
      points.insert(i + 1, Offset(x, y));
      selected = i + 1;
    });
  }

  @override
  Widget build(BuildContext context) {
    final p = points[selected];
    const labels = ['RGB', 'Rojo', 'Verde', 'Azul', 'Luminosidad'];
    const colors = [
      Colors.white,
      Colors.red,
      Colors.green,
      Colors.blue,
      Colors.amber,
    ];
    return AlertDialog(
      title: const Text('Curvas de color'),
      content: SizedBox(
        width: 420,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              DropdownButton<int>(
                value: channel,
                isExpanded: true,
                items: [
                  for (var i = 0; i < labels.length; i++)
                    DropdownMenuItem(value: i, child: Text(labels[i])),
                ],
                onChanged: (n) {
                  if (n != null) {
                    setState(() {
                      channel = n;
                      selected = 0;
                    });
                  }
                },
              ),
              const Text(
                'Toca para añadir puntos; arrástralos o ajusta Entrada y Salida. Máximo 16 puntos por canal.',
              ),
              const SizedBox(height: 12),
              AspectRatio(
                aspectRatio: 1,
                child: LayoutBuilder(
                  builder: (context, box) {
                    final size = Size(box.maxWidth, box.maxHeight);
                    return Semantics(
                      label: 'Gráfica de curva ${labels[channel]}',
                      child: GestureDetector(
                        key: const Key('color-curve-graph'),
                        dragStartBehavior: DragStartBehavior.down,
                        behavior: HitTestBehavior.opaque,
                        onTapDown: (d) =>
                            pointer(d.localPosition, size, start: true),
                        onPanStart: (d) =>
                            pointer(d.localPosition, size, start: true),
                        onPanUpdate: (d) =>
                            pointer(d.localPosition, size, start: false),
                        child: CustomPaint(
                          painter: _CurvePainter(
                            List.of(points),
                            selected,
                            colors[channel],
                          ),
                          size: size,
                        ),
                      ),
                    );
                  },
                ),
              ),
              DropdownButton<int>(
                value: selected,
                isExpanded: true,
                items: [
                  for (var i = 0; i < points.length; i++)
                    DropdownMenuItem(
                      value: i,
                      child: Text(
                        'Punto ${i + 1}: ${points[i].dx.round()} → ${points[i].dy.round()}',
                      ),
                    ),
                ],
                onChanged: (n) {
                  if (n != null) setState(() => selected = n);
                },
              ),
              Text('Entrada: ${p.dx.round()}'),
              Slider(
                key: const Key('color-curve-input'),
                min: 0,
                max: 255,
                divisions: 255,
                value: p.dx,
                onChanged: selected == 0 || selected == points.length - 1
                    ? null
                    : (x) => move(x, p.dy),
              ),
              Text('Salida: ${p.dy.round()}'),
              Slider(
                key: const Key('color-curve-output'),
                min: 0,
                max: 255,
                divisions: 255,
                value: p.dy,
                onChanged: (y) => move(p.dx, y),
              ),
              Wrap(
                spacing: 8,
                children: [
                  TextButton(
                    onPressed: points.length < 16 ? addPoint : null,
                    child: const Text('Añadir punto'),
                  ),
                  TextButton(
                    onPressed: selected > 0 && selected < points.length - 1
                        ? () {
                            setState(() {
                              points.removeAt(selected);
                              selected = 0;
                            });
                          }
                        : null,
                    child: const Text('Eliminar punto'),
                  ),
                  TextButton(
                    onPressed: () {
                      setState(() {
                        draft.channels[channel] = [
                          const Offset(0, 0),
                          const Offset(255, 255),
                        ];
                        selected = 0;
                      });
                    },
                    child: const Text('Restablecer canal'),
                  ),
                ],
              ),
              const Text(
                'Aplicar confirma los cinco canales en un solo cambio sobre la capa activa y respeta la selección. RGB se aplica primero, después cada color y al final luminosidad. La vista del lienzo cambia al aplicar.',
              ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancelar'),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(context, draft.tables),
          child: const Text('Aplicar'),
        ),
      ],
    );
  }
}

class _CurvePainter extends CustomPainter {
  _CurvePainter(this.points, this.selected, this.color);
  final List<Offset> points;
  final int selected;
  final Color color;
  @override
  void paint(Canvas canvas, Size size) {
    final rect = Offset.zero & size;
    canvas.drawRect(rect, Paint()..color = const Color(0xff181818));
    final grid = Paint()
      ..color = const Color(0xff454545)
      ..strokeWidth = 1;
    for (var i = 0; i <= 4; i++) {
      final t = i / 4;
      canvas.drawLine(
        Offset(size.width * t, 0),
        Offset(size.width * t, size.height),
        grid,
      );
      canvas.drawLine(
        Offset(0, size.height * t),
        Offset(size.width, size.height * t),
        grid,
      );
    }
    canvas.drawLine(
      Offset(0, size.height),
      Offset(size.width, 0),
      Paint()..color = const Color(0xff777777),
    );
    Offset view(Offset p) =>
        Offset(p.dx / 255 * size.width, (255 - p.dy) / 255 * size.height);
    final path = Path()..moveTo(view(points.first).dx, view(points.first).dy);
    for (final p in points.skip(1)) {
      final v = view(p);
      path.lineTo(v.dx, v.dy);
    }
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2,
    );
    for (var i = 0; i < points.length; i++) {
      canvas.drawCircle(
        view(points[i]),
        i == selected ? 7 : 5,
        Paint()..color = i == selected ? Colors.white : color,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _CurvePainter old) => true;
}
