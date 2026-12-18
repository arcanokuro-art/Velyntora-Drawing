import 'dart:async';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart';

import 'controller.dart';
import 'studio_theme.dart';

/// Small previews sampled by Rust; never exports or flattens the full document.
class LayerThumbnail extends StatefulWidget {
  const LayerThumbnail({
    super.key,
    required this.controller,
    required this.index,
  });
  final EditorController controller;
  final int index;
  @override
  State<LayerThumbnail> createState() => _LayerThumbnailState();
}

class _LayerThumbnailState extends State<LayerThumbnail> {
  ui.Image? image;
  ui.Image? lastFrame;
  Timer? debounce;
  int generation = 0;
  @override
  void initState() {
    super.initState();
    widget.controller.rasterChanges.addListener(changed);
    unawaited(load());
  }

  void changed() {
    if (identical(lastFrame, widget.controller.image)) return;
    lastFrame = widget.controller.image;
    debounce?.cancel();
    debounce = Timer(
      const Duration(milliseconds: 180),
      () => unawaited(load()),
    );
  }

  @override
  void didUpdateWidget(covariant LayerThumbnail oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller.rasterChanges.removeListener(changed);
      widget.controller.rasterChanges.addListener(changed);
    }
    if (oldWidget.index != widget.index ||
        oldWidget.controller != widget.controller) {
      unawaited(load());
    }
  }

  Future<void> load() async {
    final token = ++generation;
    final c = widget.controller;
    final handle = c.handle;
    try {
      final result = await c.engine.command({
        'op': 'layer_thumbnail',
        'handle': handle,
        'index': widget.index,
        'side': 48,
      });
      final pixels = (result['pixels'] as List).cast<int>();
      final bytes = Uint8List(pixels.length * 4);
      for (var i = 0; i < pixels.length; i++) {
        final p = pixels[i];
        bytes[i * 4] = (p >> 16) & 255;
        bytes[i * 4 + 1] = (p >> 8) & 255;
        bytes[i * 4 + 2] = p & 255;
        bytes[i * 4 + 3] = (p >> 24) & 255;
      }
      final decoded = Completer<ui.Image>();
      ui.decodeImageFromPixels(
        bytes,
        result['width'] as int,
        result['height'] as int,
        ui.PixelFormat.rgba8888,
        decoded.complete,
      );
      final next = await decoded.future;
      if (!mounted || token != generation || handle != c.handle) {
        next.dispose();
        return;
      }
      final old = image;
      setState(() => image = next);
      old?.dispose();
    } catch (_) {
      // Keep the previous preview if a layer was removed during sampling.
    }
  }

  @override
  void dispose() {
    generation++;
    widget.controller.rasterChanges.removeListener(changed);
    debounce?.cancel();
    image?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Container(
    width: 48,
    height: 52,
    decoration: BoxDecoration(
      color: StudioTheme.canvasSurround,
      border: Border.all(color: StudioTheme.border),
      borderRadius: BorderRadius.circular(5),
    ),
    padding: const EdgeInsets.all(2),
    child: image == null
        ? const Icon(Icons.image_outlined, size: 20)
        : RawImage(image: image, fit: BoxFit.contain),
  );
}
