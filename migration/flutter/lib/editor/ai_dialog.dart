import 'dart:async';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import 'controller.dart';
import 'background_model.dart';

class AiStroke {
  AiStroke(this.size, Offset first) : points = [first];
  final double size;
  final List<Offset> points;
  Map<String, dynamic> toJson() => {
    'size': size,
    'points': points.map((p) => [p.dx, p.dy]).toList(),
  };
}

/// The modal retains only viewport images and vector mask strokes. Rust owns
/// inference, cancellation and the unapplied result.
class AiDialog extends StatefulWidget {
  const AiDialog({super.key, required this.controller, this.background = false});
  final bool background;
  final EditorController controller;
  @override
  State<AiDialog> createState() => _AiDialogState();
}

class _AiDialogState extends State<AiDialog> {
  final strokes = <AiStroke>[];
  ui.Image? image;
  double size = 32;
  bool busy = false, ready = false, closing = false;
  int? pointer;
  String? error;
  double? installProgress;
  bool showOriginal = false, comparing = false;
  int get handle => widget.controller.handle;
  int get width => widget.controller.width;
  int get height => widget.controller.height;
  int get previewWidth => (width * math.min(1, 1536 / math.max(width, height)))
      .round()
      .clamp(1, 1536);
  int get previewHeight =>
      (height * math.min(1, 1536 / math.max(width, height))).round().clamp(
        1,
        1536,
      );

  @override
  void initState() {
    super.initState();
    unawaited(
      loadPreview(false).catchError((Object e) {
        if (mounted) setState(() => error = e.toString());
      }),
    );
  }

  Future<void> loadPreview(bool result) async {
    final bytes = await widget.controller.engine.bytes(
      result ? 'aiPreview' : widget.background ? 'activeLayerPreview' : 'render',
      {'handle': handle, 'width': previewWidth, 'height': previewHeight},
    );
    final completer = Completer<ui.Image>();
    ui.decodeImageFromPixels(
      bytes,
      previewWidth,
      previewHeight,
      ui.PixelFormat.rgba8888,
      completer.complete,
    );
    final next = await completer.future;
    if (!mounted) {
      next.dispose();
      return;
    }
    final old = image;
    setState(() => image = next);
    // Retire the image after the frame that replaces its painter.
    WidgetsBinding.instance.addPostFrameCallback((_) => old?.dispose());
  }

  String runtimePath() {
    if (Platform.isIOS) return '';
    if (Platform.isAndroid) return 'libonnxruntime.so';
    final root = File(Platform.resolvedExecutable).parent.path;
    if (Platform.isWindows) return '$root/onnxruntime.dll';
    if (Platform.isMacOS) return '$root/../Frameworks/libonnxruntime.dylib';
    return '$root/lib/libonnxruntime.so';
  }

  Future<String> installModel() async {
    if (widget.background) {
      return BackgroundModel.install(widget.controller.engine,handle:handle,
        progress:(value) { if(mounted && !closing) setState(()=>installProgress=value); },
        cancelled:()=>!mounted || closing);
    }
    final root = await getApplicationSupportDirectory();
    final dir = Directory('${root.path}/ai');
    await dir.create(recursive: true);
    final target = File('${dir.path}/migan_pipeline_v2.onnx');
    // Always replace from the bundled asset. The engine verifies its pinned hash
    // before every session; a damaged local copy cannot become a persistent fault.
    final data = await rootBundle.load(
      'assets/remove_ai/migan_pipeline_v2.onnx',
    );
    final temporary = File('${target.path}.tmp');
    await temporary.writeAsBytes(
      data.buffer.asUint8List(data.offsetInBytes, data.lengthInBytes),
      flush: true,
    );
    if (Platform.isWindows && await target.exists()) {
      await target.delete();
    }
    await temporary.rename(target.path);
    return target.path;
  }

  Future<void> generate() async {
    setState(() {
      busy = true;
      error = null;
      pointer = null;
    });
    try {
      if(widget.background) {
        await widget.controller.engine.command({'op':'ai_preflight','handle':handle});
        if(!mounted || closing) return;
      }
      final model = await installModel();
      if (!mounted || closing) return;
      final c = widget.controller;
      final response = await c.engine.command({
        'op': 'ai_start',
        'handle': handle,
        'model': model,
        'runtime': runtimePath(),
        'strokes': strokes.map((s) => s.toJson()).toList(),
        if(widget.background) 'task':'background',
      });
      if(mounted) setState(()=>installProgress=null);
      final job = response['job'];
      currentJob = job;
      while (mounted && !closing) {
        await Future<void>.delayed(const Duration(milliseconds: 200));
        if (!mounted || closing) return;
        final status = await c.engine.command({
          'op': 'ai_status',
          'handle': handle,
          'job': job,
        });
        if (status['done'] == true) {
          if (status['error'] != null) {
            throw StateError(status['error'] as String);
          }
          if (status['ready'] != true) {
            throw StateError('La tarea fue cancelada');
          }
          await loadPreview(true);
          if (mounted) {
            setState(() {
              ready = true;
              busy = false;
            });
          }
          return;
        }
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          error = EditorController.readableError(e);
          busy = false;
        });
      }
    }
  }

  Future<void> finish(bool apply) async {
    if (closing) return;
    setState(() => closing = true);
    try {
      if (apply) {
        // status supplies the current job id via the dialog's generation token.
        await widget.controller.edit('ai_apply', {'job': currentJob});
      } else {
        await widget.controller.engine.command({
          'op': 'ai_cancel',
          'handle': handle,
        });
      }
      if (mounted) Navigator.pop(context);
    } catch (e) {
      if (mounted) {
        setState(() {
          error = EditorController.readableError(e);
          closing = false;
        });
      }
    }
  }

  Object? currentJob;

  @override
  void dispose() {
    closing = true;
    unawaited(
      widget.controller.engine
          .command({'op': 'ai_cancel', 'handle': handle})
          .catchError((Object _) => <String, dynamic>{}),
    );
    image?.dispose();
    super.dispose();
  }

  void point(PointerEvent event, Size canvasSize, {bool first = false}) {
    if (widget.background || busy || ready || closing || image == null) return;
    if (first) {
      if (strokes.length >= 4096 ||
          strokes.fold<int>(0, (n, s) => n + s.points.length) >= 65536) {
        setState(
          () => error =
              'La máscara alcanzó su límite. Limpia o procesa esta zona.',
        );
        return;
      }
      pointer = event.pointer;
    }
    if (pointer != event.pointer) return;
    final p = Offset(
      (event.localPosition.dx / canvasSize.width * width).clamp(
        0,
        width.toDouble(),
      ),
      (event.localPosition.dy / canvasSize.height * height).clamp(
        0,
        height.toDouble(),
      ),
    );
    if (first) {
      setState(() => strokes.add(AiStroke(size, p)));
    } else if ((strokes.last.points.last - p).distance >= 0.5) {
      if (strokes.fold<int>(0, (n, s) => n + s.points.length) >= 65536) {
        pointer = null;
        return;
      }
      setState(() => strokes.last.points.add(p));
    }
  }

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: false,
    onPopInvokedWithResult: (didPop, _) {
      if (!didPop) unawaited(finish(false));
    },
    child: Dialog(
      insetPadding: const EdgeInsets.all(12),
      child: SizedBox(
        width: 1100,
        height: 760,
        child: Padding(
          padding: const EdgeInsets.all(12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(
                widget.background ? 'Quitar fondo · BiRefNet Lite' : 'Eliminar con IA · MI-GAN',
                style: const TextStyle(fontSize: 20),
              ),
              const SizedBox(height: 8),
              Text(
                ready
                    ? 'Revisa el resultado. Aplicar crea un único paso de Deshacer.'
                    : widget.background
                    ? 'Se quitará el fondo de toda la capa seleccionada. Las demás capas se conservan. Funciona sin Internet; la versión normal usa aproximadamente 6 GB de RAM al procesar y puede tardar. Puedes cancelar.'
                    : 'Pinta sobre la zona que quieres quitar de la capa activa. Conserva fondo alrededor. La selección limita la zona y se mantiene la transparencia. Funciona sin conexión.',
              ),
              Expanded(
                child: LayoutBuilder(
                  builder: (context, box) {
                    final scale = math.min(
                      box.maxWidth / width,
                      box.maxHeight / height,
                    );
                    final area = Size(width * scale, height * scale);
                    return Center(
                      child: SizedBox(
                        width: area.width,
                        height: area.height,
                        child: Listener(
                          onPointerDown: (e) {
                            if (pointer == null) point(e, area, first: true);
                          },
                          onPointerMove: (e) => point(e, area),
                          onPointerUp: (e) {
                            if (pointer == e.pointer) pointer = null;
                          },
                          onPointerCancel: (e) {
                            if (pointer == e.pointer) pointer = null;
                          },
                          child: CustomPaint(
                            painter: AiPainter(
                              image,
                              ready ? const [] : strokes,
                              width,
                              height,
                            ),
                          ),
                        ),
                      ),
                    );
                  },
                ),
              ),
              if (busy) LinearProgressIndicator(value:installProgress),
              if(busy && installProgress!=null) Text('Preparando modelo: ${(installProgress!*100).round()} %'),
              if(busy && installProgress==null && widget.background) const Text('Separando el sujeto del fondo…'),
              if (error != null)
                Text(error!, style: TextStyle(color: Theme.of(context).colorScheme.error)),
              Wrap(
                spacing: 8,
                runSpacing: 4,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  if (!widget.background) ...[
                  Text('Pincel: ${size.round()} px'),
                  SizedBox(
                    width: 170,
                    child: Slider(
                      min: 4,
                      max: 200,
                      value: size,
                      onChanged: busy || ready
                          ? null
                          : (v) => setState(() => size = v),
                    ),
                  ),
                  TextButton(
                    onPressed: busy || ready || strokes.isEmpty
                        ? null
                        : () => setState(() {
                            strokes.removeLast();
                          }),
                    child: const Text('Deshacer máscara'),
                  ),
                  TextButton(
                    onPressed: busy || ready
                        ? null
                        : () => setState(() {
                            strokes.clear();
                            error = null;
                          }),
                    child: const Text('Limpiar máscara'),
                  ),
                  ],
                  if(widget.background && ready) TextButton(
                    onPressed:closing || comparing?null:() async {
                      setState(()=>comparing=true);
                      try {
                        await loadPreview(showOriginal);
                        if(mounted) setState(()=>showOriginal=!showOriginal);
                      } catch(e) {
                        if(mounted) setState(()=>error=EditorController.readableError(e));
                      } finally { if(mounted) setState(()=>comparing=false); }
                    },child:Text(showOriginal?'Ver resultado':'Ver original')),
                  TextButton(
                    onPressed: closing ? null : () => finish(false),
                    child: const Text('Cancelar'),
                  ),
                  if (!ready)
                    FilledButton(
                      onPressed: busy || (!widget.background && strokes.isEmpty) ? null : generate,
                      child: Text(busy ? 'Procesando…' : widget.background ? 'Quitar fondo' : 'Generar resultado'),
                    ),
                  if (ready)
                    FilledButton(
                      onPressed: closing ? null : () => finish(true),
                      child: const Text('Aplicar resultado'),
                    ),
                ],
              ),
            ],
          ),
        ),
      ),
    ),
  );
}

class AiPainter extends CustomPainter {
  AiPainter(this.image, this.strokes, this.width, this.height);
  final ui.Image? image;
  final List<AiStroke> strokes;
  final int width, height;
  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(
      Offset.zero & size,
      Paint()..color = const Color(0xff777777),
    );
    for(double y=0;y<size.height;y+=16) {
      for(double x=0;x<size.width;x+=16) {
        canvas.drawRect(Rect.fromLTWH(x,y,16,16).intersect(Offset.zero & size),Paint()..color=((x/16).floor()+(y/16).floor()).isEven?const Color(0xffeeeeee):const Color(0xffcccccc));
      }
    }
    if (image != null) {
      canvas.drawImageRect(
        image!,
        Rect.fromLTWH(0, 0, image!.width.toDouble(), image!.height.toDouble()),
        Offset.zero & size,
        Paint(),
      );
    }
    canvas.save();
    canvas.scale(size.width / width, size.height / height);
    // A single offscreen alpha layer prevents overlapping mask segments from
    // darkening each other. It is bounded by the preview, not document pixels.
    canvas.saveLayer(
      Rect.fromLTWH(0, 0, width.toDouble(), height.toDouble()),
      Paint()..color = const Color(0x88ffffff),
    );
    for (final stroke in strokes) {
      final paint = Paint()
        ..color = const Color(0xffff3355)
        ..strokeWidth = stroke.size
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round
        ..style = PaintingStyle.stroke;
      if (stroke.points.length == 1) {
        canvas.drawCircle(
          stroke.points.first,
          stroke.size / 2,
          Paint()..color = const Color(0xffff3355),
        );
      } else {
        final path = Path()
          ..moveTo(stroke.points.first.dx, stroke.points.first.dy);
        for (final p in stroke.points.skip(1)) {
          path.lineTo(p.dx, p.dy);
        }
        canvas.drawPath(path, paint);
      }
    }
    canvas.restore();
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant AiPainter oldDelegate) => true;
}
