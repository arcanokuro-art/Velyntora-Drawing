import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'controller.dart';
import 'object_model.dart';

class ObjectEditorDialog extends StatefulWidget {
  const ObjectEditorDialog({
    super.key,
    required this.controller,
    required this.draft,
  });
  final EditorController controller;
  final ObjectDraft draft;
  @override
  State<ObjectEditorDialog> createState() => _ObjectEditorDialogState();
}

class _ObjectEditorDialogState extends State<ObjectEditorDialog> {
  ObjectDraft get d => widget.draft;
  late final List<TextEditingController> geometry;
  late final TextEditingController content, fontSize, wrap, hex;
  bool busy = false, textChanged = false;
  String? error;
  @override
  void initState() {
    super.initState();
    geometry = [
      for (final n in d.transform) TextEditingController(text: pretty(n)),
    ];
    final style = (d.text?['style'] as List?) ?? [32, -16777216, 0, 0, 400];
    content = TextEditingController(text: d.text?['content'] as String? ?? '');
    fontSize = TextEditingController(text: '${style[0]}');
    wrap = TextEditingController(text: '${style[4]}');
    hex = TextEditingController(
      text: (style[1] as int).toUnsigned(32).toRadixString(16).padLeft(8, '0'),
    );
  }

  @override
  void dispose() {
    for (final field in [...geometry, content, fontSize, wrap, hex]) {
      field.dispose();
    }
    super.dispose();
  }

  String pretty(double n) =>
      n == n.roundToDouble() ? n.toInt().toString() : n.toStringAsFixed(2);
  void sync() {
    for (var i = 0; i < 9; i++) {
      geometry[i].text = pretty(d.transform[i]);
    }
  }

  void move(Offset delta) {
    setState(() {
      d.transform[4] += delta.dx;
      d.transform[5] += delta.dy;
      sync();
    });
  }

  void update(int index, String value) {
    final number = double.tryParse(value);
    if (number != null && number.isFinite) {
      setState(() => d.transform[index] = number);
    }
  }

  void readGeometry() {
    for (var i = 0; i < 9; i++) {
      final n = double.tryParse(geometry[i].text);
      if (n == null || !n.isFinite) {
        throw StateError('Valor inválido: ${labels[i]}');
      }
      d.transform[i] = n;
    }
  }

  Future<void> glyphs() async {
    if (d.text == null || !textChanged) return;
    final size = int.tryParse(fontSize.text),
        width = int.tryParse(wrap.text),
        color = int.tryParse(hex.text, radix: 16);
    if (size == null ||
        width == null ||
        color == null ||
        hex.text.length != 8) {
      throw StateError('Revisa la letra, el ancho y el color AARRGGBB');
    }
    final style = (d.text!['style'] as List).cast<int>();
    d.text = {
      'content': content.text,
      'style': [size, color.toSigned(32), style[2], style[3], width],
    };
    await d.renderText();
    textChanged = false;
    sync();
  }

  Future<void> perform({bool apply = false}) async {
    setState(() {
      busy = true;
      error = null;
    });
    try {
      readGeometry();
      await glyphs();
      d.validate();
      if (apply) {
        await widget.controller.applyObject(
          d.metadata,
          d.encoded,
          await d.rgba(),
        );
        if (mounted) {
          Navigator.pop(context, true);
        }
      }
    } catch (e) {
      if (mounted) {
        setState(() => error = e.toString());
      }
    } finally {
      if (mounted) {
        setState(() => busy = false);
      }
    }
  }

  Widget field(int index) => Padding(
    padding: const EdgeInsets.only(bottom: 8),
    child: TextField(
      controller: geometry[index],
      enabled: !busy,
      keyboardType: const TextInputType.numberWithOptions(
        decimal: true,
        signed: true,
      ),
      decoration: InputDecoration(labelText: labels[index], isDense: true),
      onChanged: (value) => update(index, value),
    ),
  );
  Widget controls() => SingleChildScrollView(
    child: Padding(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (d.text != null) ...[
            TextField(
              controller: content,
              enabled: !busy,
              maxLines: 4,
              maxLength: 4096,
              decoration: const InputDecoration(
                labelText: 'Contenido del texto',
              ),
              onChanged: (_) => textChanged = true,
            ),
            Row(
              children: [
                Expanded(
                  child: TextField(
                    controller: fontSize,
                    enabled: !busy,
                    keyboardType: TextInputType.number,
                    decoration: const InputDecoration(labelText: 'Letra (px)'),
                    onChanged: (_) => textChanged = true,
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: TextField(
                    controller: wrap,
                    enabled: !busy,
                    keyboardType: TextInputType.number,
                    decoration: const InputDecoration(
                      labelText: 'Ancho de texto',
                    ),
                    onChanged: (_) => textChanged = true,
                  ),
                ),
              ],
            ),
            DropdownButton<int>(
              isExpanded: true,
              value: (d.text!['style'] as List)[2] as int,
              items: const [
                DropdownMenuItem(value: 0, child: Text('Sans serif')),
                DropdownMenuItem(value: 1, child: Text('Serif')),
                DropdownMenuItem(value: 2, child: Text('Monoespaciada')),
              ],
              onChanged: busy
                  ? null
                  : (n) {
                      if (n != null) {
                        setState(() {
                          (d.text!['style'] as List)[2] = n;
                          textChanged = true;
                        });
                      }
                    },
            ),
            Wrap(
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                const Text('Negrita'),
                Checkbox(
                  value: (((d.text!['style'] as List)[3] as int) & 1) != 0,
                  onChanged: busy
                      ? null
                      : (yes) {
                          setState(() {
                            final s = d.text!['style'] as List;
                            s[3] = (s[3] as int) ^ 1;
                            textChanged = true;
                          });
                        },
                ),
                const Text('Cursiva'),
                Checkbox(
                  value: (((d.text!['style'] as List)[3] as int) & 2) != 0,
                  onChanged: busy
                      ? null
                      : (yes) {
                          setState(() {
                            final s = d.text!['style'] as List;
                            s[3] = (s[3] as int) ^ 2;
                            textChanged = true;
                          });
                        },
                ),
              ],
            ),
            TextField(
              controller: hex,
              enabled: !busy,
              maxLength: 8,
              decoration: const InputDecoration(
                labelText: 'Color AARRGGBB',
                prefixText: '#',
              ),
              onChanged: (_) => textChanged = true,
            ),
            TextButton(
              onPressed: busy ? null : () => perform(),
              child: const Text('Actualizar vista previa'),
            ),
            const Divider(),
          ],
          const Text('Arrastra el objeto en la vista previa para moverlo.'),
          const SizedBox(height: 12),
          for (final i in [4, 5, 6, 7, 8]) field(i),
          Wrap(
            children: [
              IconButton(
                tooltip: 'Voltear horizontalmente',
                onPressed: busy
                    ? null
                    : () => setState(() {
                        d.transform[6] = -d.transform[6];
                        sync();
                      }),
                icon: const Icon(Icons.flip),
              ),
              IconButton(
                tooltip: 'Voltear verticalmente',
                onPressed: busy
                    ? null
                    : () => setState(() {
                        d.transform[7] = -d.transform[7];
                        sync();
                      }),
                icon: const Icon(Icons.flip_camera_android),
              ),
              IconButton(
                tooltip: 'Girar 90°',
                onPressed: busy
                    ? null
                    : () => setState(() {
                        d.transform[8] = (d.transform[8] + 90) % 360;
                        sync();
                      }),
                icon: const Icon(Icons.rotate_90_degrees_cw),
              ),
            ],
          ),
          const Divider(),
          const Text('Recorte en píxeles de la imagen original'),
          const SizedBox(height: 12),
          for (final i in [0, 1, 2, 3]) field(i),
          TextButton(
            onPressed: busy
                ? null
                : () => setState(() {
                    d.transform[0] = 0;
                    d.transform[1] = 0;
                    d.transform[2] = d.image.width.toDouble();
                    d.transform[3] = d.image.height.toDouble();
                    sync();
                  }),
            child: const Text('Quitar recorte'),
          ),
          Text('Origen: ${d.image.width} × ${d.image.height} px'),
        ],
      ),
    ),
  );
  @override
  Widget build(BuildContext context) {
    final screen = MediaQuery.sizeOf(context);
    final available =
        screen.height - MediaQuery.viewInsetsOf(context).bottom - 32;
    return PopScope(
      canPop: !busy,
      child: Dialog(
        insetPadding: const EdgeInsets.all(12),
        child: SizedBox(
          width: math.min(1000, screen.width - 24),
          height: math.min(760.0, available).clamp(180.0, double.infinity),
          child: Column(
            children: [
              Padding(
                padding: const EdgeInsets.all(12),
                child: Row(
                  children: [
                    Expanded(
                      child: Text(
                        d.text == null
                            ? 'Transformar imagen'
                            : 'Texto editable',
                        style: Theme.of(context).textTheme.titleLarge,
                      ),
                    ),
                    IconButton(
                      tooltip: 'Cancelar',
                      onPressed: busy
                          ? null
                          : () => Navigator.pop(context, false),
                      icon: const Icon(Icons.close),
                    ),
                  ],
                ),
              ),
              if (busy) const LinearProgressIndicator(minHeight: 2),
              Expanded(
                child: LayoutBuilder(
                  builder: (context, box) {
                    final preview = LayoutBuilder(
                      builder: (context, bounds) {
                        final fit = math
                            .min(
                              (bounds.maxWidth - 24) / widget.controller.width,
                              (bounds.maxHeight - 24) /
                                  widget.controller.height,
                            )
                            .clamp(0.001, 100.0);
                        return GestureDetector(
                          onPanUpdate: busy
                              ? null
                              : (event) => move(event.delta / fit),
                          child: CustomPaint(
                            size: Size.infinite,
                            painter: ObjectPreview(
                              d,
                              widget.controller.width,
                              widget.controller.height,
                              fit,
                            ),
                          ),
                        );
                      },
                    );
                    return box.maxWidth >= 650
                        ? Row(
                            children: [
                              Expanded(child: preview),
                              SizedBox(width: 300, child: controls()),
                            ],
                          )
                        : Column(
                            children: [
                              SizedBox(
                                height: math.min(220, box.maxHeight * 0.4),
                                child: preview,
                              ),
                              Expanded(child: controls()),
                            ],
                          );
                  },
                ),
              ),
              if (error != null)
                Padding(
                  padding: const EdgeInsets.all(8),
                  child: Text(
                    error!,
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.error,
                    ),
                  ),
                ),
              Padding(
                padding: const EdgeInsets.all(12),
                child: Row(
                  children: [
                    const Expanded(
                      child: Text(
                        'La fuente se conserva al guardar el proyecto.',
                      ),
                    ),
                    TextButton(
                      onPressed: busy
                          ? null
                          : () => Navigator.pop(context, false),
                      child: const Text('Cancelar'),
                    ),
                    FilledButton(
                      onPressed: busy ? null : () => perform(apply: true),
                      child: const Text('Aplicar'),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

const labels = [
  'Recorte: izquierda',
  'Recorte: arriba',
  'Recorte: derecha',
  'Recorte: abajo',
  'Centro X',
  'Centro Y',
  'Anchura (px)',
  'Altura (px)',
  'Rotación (grados)',
];

class ObjectPreview extends CustomPainter {
  ObjectPreview(this.d, this.width, this.height, this.fit);
  final ObjectDraft d;
  final int width, height;
  final double fit;
  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawColor(const Color(0xff202020), BlendMode.src);
    final offset = Offset(
      (size.width - width * fit) / 2,
      (size.height - height * fit) / 2,
    );
    canvas.save();
    canvas.translate(offset.dx, offset.dy);
    canvas.scale(fit);
    canvas.clipRect(Rect.fromLTWH(0, 0, width.toDouble(), height.toDouble()));
    canvas.drawColor(const Color(0xffeeeeee), BlendMode.src);
    final t = d.transform;
    final crop = Rect.fromLTRB(t[0], t[1], t[2], t[3]);
    if (crop.width <= 0 || crop.height <= 0 || t[6] == 0 || t[7] == 0) {
      canvas.restore();
      return;
    }
    canvas.save();
    canvas.translate(t[4], t[5]);
    canvas.rotate(t[8] * math.pi / 180);
    canvas.scale(t[6] / crop.width, t[7] / crop.height);
    canvas.translate(-crop.center.dx, -crop.center.dy);
    canvas.clipRect(crop);
    canvas.drawImage(
      d.image,
      Offset.zero,
      Paint()..filterQuality = FilterQuality.medium,
    );
    canvas.restore();
    canvas.restore();
    canvas.drawRect(
      Rect.fromLTWH(offset.dx, offset.dy, width * fit, height * fit),
      Paint()
        ..color = Colors.grey
        ..style = PaintingStyle.stroke,
    );
  }

  @override
  bool shouldRepaint(covariant ObjectPreview old) => true;
}
