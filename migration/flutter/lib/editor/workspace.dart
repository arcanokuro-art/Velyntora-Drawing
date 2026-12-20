import 'dart:async';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'canvas.dart';
import 'color_dialog.dart';
import 'color_memory.dart';
import 'ai_dialog.dart';
import 'print_service.dart';
import 'dimensions_dialog.dart';
import 'effects_dialog.dart';
import 'document_actions.dart';
import 'color_curves_dialog.dart';
import 'controller.dart';
import 'object_model.dart';
import 'object_dialog.dart';
import 'studio_theme.dart';
import 'layer_thumbnail.dart';

const tools = <(String, IconData)>[
  ('Eliminar con IA', Icons.auto_fix_high),
  ('Texto', Icons.text_fields),
  ('Transformar objeto', Icons.transform),
  ('Pincel', Icons.brush),
  ('Lápiz', Icons.edit),
  ('Borrador', Icons.auto_fix_normal),
  ('Cubeta', Icons.format_color_fill),
  ('Degradado', Icons.gradient),
  ('Cuentagotas', Icons.colorize),
  ('Línea/curva', Icons.timeline),
  ('Rectángulo', Icons.crop_square),
  ('Elipse', Icons.circle_outlined),
  ('Triángulo', Icons.change_history),
  ('Rectángulo redondeado', Icons.rounded_corner),
  ('Forma libre', Icons.gesture),
  ('Rectángulo relleno', Icons.square),
  ('Elipse rellena', Icons.circle),
  ('Triángulo relleno', Icons.change_history),
  ('Rectángulo redondeado relleno', Icons.rounded_corner),
  ('Forma libre rellena', Icons.gesture),
  ('Selección rectangular', Icons.select_all),
  ('Selección elíptica', Icons.circle_outlined),
  ('Lazo', Icons.gesture),
  ('Varita', Icons.auto_fix_high),
  ('Mover selección', Icons.open_with),
  ('Mover píxeles', Icons.drive_file_move),
  ('Tampón', Icons.copy),
  ('Recoloración', Icons.color_lens),
  ('Zoom', Icons.zoom_in),
  ('Desplazar', Icons.pan_tool),
];

class Workspace extends StatefulWidget {
  const Workspace({super.key, required this.controller, this.onHome});
  final EditorController controller;
  final VoidCallback? onHome;
  @override
  State<Workspace> createState() => _WorkspaceState();
}

class _WorkspaceState extends State<Workspace> {
  EditorController get c => widget.controller;
  bool busy = false;
  bool layersVisible = true;
  bool toolsVisible = true;
  final colorMemory = ColorMemory();
  final canvasKey = GlobalKey<DrawingCanvasState>();
  final collapsedGroups = <String>{'Figuras sin relleno','Figuras con relleno'};
  Future<void> run(Future<void> Function() action) async {
    if (busy) return;
    setState(() => busy = true);
    try {
      await action();
    } catch (e) {
      if (mounted) {
        c.showError(e);
      }
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  Future<bool> discard() async {
    if (!c.dirty && !c.hasCurve) return true;
    return await showDialog<bool>(
          context: context,
          builder: (context) => AlertDialog(
            title: const Text('Hay cambios sin guardar'),
            content: const Text(
              'Guarda tu proyecto antes de continuar si quieres conservar estos cambios.',
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.pop(context, false),
                child: const Text('Volver'),
              ),
              TextButton(
                onPressed: () => Navigator.pop(context, true),
                child: const Text('Continuar sin guardar'),
              ),
            ],
          ),
        ) ??
        false;
  }

  Future<void> returnHome() async {
    widget.onHome?.call();
  }

  Future<void> create() async {
    await chooseNewDocument(context, c, discard: discard);
  }

  Future<void> open() async {
    await chooseOpenDocument(context, c, discard: discard);
  }

  Future<void> save({bool png = false, String? format}) async {
    final selected = format ?? (png ? 'png' : null);
    const extensions = {'jpeg': 'jpg', 'tiff': 'tif'};
    final bytes = selected != null ? await c.export(selected) : await c.save();
    final name = selected != null
        ? 'dibujo.${extensions[selected] ?? selected}'
        : 'dibujo.vlycore';
    final uri = await FilePicker.saveFile(
      fileName: name,
      bytes: bytes,
      mimeType: selected == null
          ? 'application/octet-stream'
          : selected == 'ppm'
          ? 'image/x-portable-pixmap'
          : selected == 'ora'
          ? 'image/openraster'
          : selected == 'pdf'
          ? 'application/pdf'
          : 'image/${selected == 'ico' ? 'x-icon' : selected}',
    );
    if (uri != null) {
      if (selected == null) {
        c.saved(uri.pathSegments.last, epoch: c.lastSavedSnapshotEpoch);
        await c.rememberProject(bytes, uri.pathSegments.last);
      }
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(const SnackBar(content: Text('Archivo guardado')));
      }
    }
  }

  Future<void> showObject(ObjectDraft draft) async {
    try {
      if (!mounted) return;
      await showDialog<bool>(
        context: context,
        barrierDismissible: false,
        builder: (_) => ObjectEditorDialog(controller: c, draft: draft),
      );
    } finally {
      draft.dispose();
    }
  }

  Future<void> placeImage() async {
    final file = await FilePicker.pickFile();
    if (file == null) return;
    await c.finishCurve();
    final source = await file.readAsBytes();
    final preview = await c.decodeImage(
      source,
      hint: file.name.toLowerCase().endsWith('.tga') ? 4 : -1,
    );
    final draft = await ObjectDraft.decode(
      source,
      c.width,
      c.height,
      name: file.name,
      decoded: preview,
    );
    await showObject(draft);
  }

  Future<void> insertText() async {
    await c.finishCurve();
    await showObject(
      await ObjectDraft.textDraft(
        c.width,
        c.height,
        c.color.withValues(alpha: c.color.a * c.opacity),
      ),
    );
  }

  Future<void> editObject() async {
    await c.finishCurve();
    final info = await c.command('object_info');
    final retained = (info['object'] as Map?)?.cast<String, dynamic>();
    if (retained == null) {
      throw StateError(
        'Selecciona una capa de texto o imagen que conserve su fuente editable.',
      );
    }
    final source = await c.objectSource();
    final preview = await c.decodeImage(source);
    final draft = await ObjectDraft.decode(
      source,
      c.width,
      c.height,
      retained: retained,
      decoded: preview,
      name: c.layers[c.active]['name'] as String,
    );
    await showObject(draft);
  }

  Future<void> colorDialog() async {
    await colorMemory.load();
    if (!mounted) return;
    final value = await showDialog<Color>(context:context,
      builder:(_) => ColorDialog(initial:c.color,memory:colorMemory,palette:palette));
    if (value != null) {
      c.settings(ink:value);
      await colorMemory.remember(value.toARGB32());
    }
  }

  Future<void> removeBackground() async {
    await c.finishCurve();
    if(!mounted) return;
    await showDialog<void>(context:context,barrierDismissible:false,
      builder:(_)=>AiDialog(controller:c,background:true));
  }

  Future<void> brushes() async {
    var query = '';
    String? category;
    final id = await showDialog<int>(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, update) {
          final presets = <Map<String, dynamic>>[
            {'id': 0, 'name': 'Clásico', 'category': 'Básicos'},
            ...c.presets,
          ];
          final visible = presets.where((p) =>
            (category == null || p['category'] == category) &&
            ('${p['name']} ${p['category']}').toLowerCase().contains(query));
          return AlertDialog(
            title: const Text('Elegir pincel'),
            content: SizedBox(
              width: 560,
              height: MediaQuery.sizeOf(context).height * .58,
              child: Column(
                children: [
                  TextField(
                    key: const Key('brush-search'),
                    decoration: const InputDecoration(
                      hintText: 'Buscar por nombre o categoría',
                      prefixIcon: Icon(Icons.search),
                      border: OutlineInputBorder(),
                      isDense: true,
                    ),
                    onChanged: (value) =>
                        update(() => query = value.trim().toLowerCase()),
                  ),
                  const SizedBox(height: 10),
                  DropdownButton<String>(
                    isExpanded: true,
                    value: category ?? '',
                    items: [
                      const DropdownMenuItem(
                        value: '',
                        child: Text('Todas las categorías'),
                      ),
                      for (final name in presets.map((p) => p['category'] as String).toSet())
                        DropdownMenuItem(value: name, child: Text(name)),
                    ],
                    onChanged: (value) => update(() {
                      category = value == '' ? null : value;
                    }),
                  ),
                  const Divider(),
                  Expanded(
                    child: visible.isEmpty
                        ? const Center(child: Text('No hay pinceles con ese nombre.'))
                        : ListView(
                            children: [
                              for (final preset in visible)
                                ListTile(
                                  key: ValueKey('brush-preset-${preset['id']}'),
                                  selected: c.brushId == preset['id'],
                                  selectedTileColor: StudioTheme.selection,
                                  shape: RoundedRectangleBorder(
                                    borderRadius: BorderRadius.circular(8),
                                  ),
                                  leading: Icon(
                                    c.brushId == preset['id']
                                        ? Icons.check_circle_outline
                                        : Icons.brush_outlined,
                                  ),
                                  title: Text(preset['name'] as String),
                                  subtitle: Text(preset['category'] as String),
                                  onTap: () => Navigator.pop(context, preset['id'] as int),
                                ),
                            ],
                          ),
                  ),
                ],
              ),
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.pop(context),
                child: const Text('Cerrar'),
              ),
            ],
          );
        },
      ),
    );
    if (id != null) {
      try {
        await c.chooseBrush(id);
      } catch (e) {
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(e.toString())),
          );
        }
      }
    }
  }

  Future<void> editAction(String action) async {
    await c.finishCurve();
    if (['all', 'none', 'invert'].contains(action)) {
      await c.selectRegion(action, []);
    } else if ([
      'flip_h',
      'flip_v',
      'rotate_cw',
      'rotate_ccw',
    ].contains(action)) {
      await c.edit('transform', {'kind': action});
    } else {
      await c.edit(action);
    }
  }

  Future<void> adjustment(String kind) async {
    await c.finishCurve();
    if (!mounted) return;
    if (kind == 'curves') {
      final tables = await showDialog<List<List<int>>>(
        context: context,
        builder: (_) => const ColorCurvesDialog(),
      );
      if (tables != null) {
        await c.edit('adjust', {'kind': 'curves', 'tables': tables});
      }
      return;
    }
    const controls = <String, List<(String, String, double, double, double)>>{
      'brightness': [
        ('brightness', 'Brillo', 0, -100, 100),
        ('contrast', 'Contraste', 0, -100, 100),
      ],
      'hsl': [
        ('hue', 'Tono', 0, -180, 180),
        ('saturation', 'Saturación', 100, 0, 200),
        ('lightness', 'Luminosidad', 0, -100, 100),
      ],
      'posterize': [('bands', 'Niveles', 8, 2, 256)],
      'levels': [
        ('black', 'Negro de entrada', 0, 0, 254),
        ('white', 'Blanco de entrada', 255, 1, 255),
        ('gamma', 'Gamma × 100', 100, 10, 300),
        ('outputBlack', 'Negro de salida', 0, 0, 255),
        ('outputWhite', 'Blanco de salida', 255, 0, 255),
      ],
      'auto_levels': [('clip', 'Recorte del histograma (‰)', 5, 0, 50)],
    };
    final fields = controls[kind] ?? [];
    final values = <String, double>{for (final f in fields) f.$1: f.$3};
    if (fields.isNotEmpty) {
      final apply = await showDialog<bool>(
        context: context,
        builder: (context) => StatefulBuilder(
          builder: (context, setDialog) => AlertDialog(
            title: Text(adjustmentNames[kind]!),
            content: SizedBox(
              width: 400,
              child: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    for (final f in fields) ...[
                      Text('${f.$2}: ${values[f.$1]!.round()}'),
                      Slider(
                        min: f.$4,
                        max: f.$5,
                        value: values[f.$1]!,
                        onChanged: (n) =>
                            setDialog(() => values[f.$1] = n.roundToDouble()),
                      ),
                    ],
                    const Text(
                      'Se aplica a la capa activa y respeta la selección. Puedes deshacer el resultado.',
                    ),
                  ],
                ),
              ),
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.pop(context, false),
                child: const Text('Cancelar'),
              ),
              FilledButton(
                onPressed: () => Navigator.pop(context, true),
                child: const Text('Aplicar'),
              ),
            ],
          ),
        ),
      );
      if (apply != true) return;
    }
    await c.edit('adjust', {'kind': kind, ...values});
  }

  Future<void> printCurrent() async {
    await printDocument(c);
  }

  Future<void> dimensions(String action) async {
    await c.finishCurve();
    if (!mounted) return;
    if (action == 'crop_selection') {
      await c.edit(action);
      return;
    }
    final args = await showDialog<Map<String, dynamic>>(
      context: context,
      builder: (_) => DimensionsDialog(
        width: c.width,
        height: c.height,
        canvas: action == 'resize_canvas',
      ),
    );
    if (args != null) await c.edit(action, args);
  }

  Future<void> advancedEffect(String family) async {
    await c.finishCurve();
    if (!mounted) return;
    final spec = await chooseEffect(context, family);
    if (spec == null || !mounted) return;
    final args = await showDialog<Map<String, dynamic>>(
      context: context,
      builder: (_) => EffectDialog(spec: spec, color: c.color.toARGB32()),
    );
    if (args != null) await c.edit('advanced_effect', args);
  }

  Future<void> effect(int kind) async {
    await c.finishCurve();
    if (!mounted) return;
    double amount = kind == 0 ? 5 : 25;
    final apply = await showDialog<bool>(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, setDialog) => AlertDialog(
          title: Text(effectNames[kind]),
          content: SizedBox(
            width: 360,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Text('Intensidad: ${amount.round()}'),
                Slider(
                  min: 1,
                  max: 100,
                  value: amount,
                  onChanged: (n) => setDialog(() => amount = n.roundToDouble()),
                ),
                const Text(
                  'Se aplica a la capa activa y respeta la selección.',
                ),
              ],
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: const Text('Cancelar'),
            ),
            FilledButton(
              onPressed: () => Navigator.pop(context, true),
              child: const Text('Aplicar'),
            ),
          ],
        ),
      ),
    );
    if (apply == true) {
      await c.edit('effect', {'kind': kind, 'amount': amount.round()});
    }
  }

  Future<void> renameLayer() async {
    final name = TextEditingController(
      text: c.layers[c.active]['name'] as String,
    );
    final result = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Nombre de capa'),
        content: TextField(controller: name, maxLength: 256, autofocus: true),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('Cancelar'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('Guardar'),
          ),
        ],
      ),
    );
    if (result == true) await c.layer('rename', c.active, name.text);
    name.dispose();
  }

  void help() => showDialog<void>(
    context: context,
    builder: (context) => AlertDialog(
      title: const Text('Ayuda · área de trabajo'),
      content: const SingleChildScrollView(
        child: Text(
          'Elige una herramienta a la izquierda y dibuja en el lienzo central. Pulsa Dibujar, Editar u Organizar para desplegar sus herramientas; la lista se puede desplazar. Dentro de Dibujar, Figuras sin relleno y Figuras con relleno se abren por separado. El botón de herramientas en la barra superior oculta o muestra todo el panel izquierdo, independientemente de Capas.\n\nPulsa el círculo de color para elegir tono, saturación y brillo, escribir HEX o RGB, y consultar recientes o guardar favoritos. Aplicar confirma el nuevo color; Cancelar conserva el anterior. El grosor de las figuras sin relleno no cambia el tamaño del pincel.\n\nEditar → Recortar permite dibujar un marco, moverlo por su interior y ajustar sus bordes y esquinas. Aplicar recorte o Intro recorta todas las capas; Cancelar recorte o Escape conserva el dibujo. Deshacer recupera el documento completo. Imagen → Recortar a selección conserva el recorte directo de una selección existente.\n\nPincel y lápiz pintan; el borrador elimina píxeles de la capa activa. La cubeta rellena zonas conectadas según la tolerancia. Las figuras se trazan arrastrando entre dos puntos. El degradado va del color actual a transparente.\n\nEn Capas puedes añadir, ocultar, duplicar, cambiar opacidad y orden. La capa superior se dibuja encima.\n\nUsa la rueda del ratón para acercar o alejar y la herramienta Desplazar para mover la vista. Los botones inferiores permiten encajar el lienzo. El lápiz digital utiliza la presión disponible.\n\nImagen permite redimensionar todas las capas, cambiar el tamaño del lienzo con nueve anclajes o recortar al contorno de la selección. Cambiar el tamaño de imagen rasteriza los objetos; Deshacer recupera dimensiones, capas y fuentes. El historial usa archivos temporales al superar el presupuesto de memoria, con límite de 256 MiB en disco por documento.\n\nGuarda como proyecto .vlycore para conservar capas y objetos editables. Abrir o exportar ORA intercambia capas rasterizadas, nombres, orden, opacidad y modos de mezcla; no conserva texto editable ni fuentes de objetos. Los grupos ORA aún no se admiten. Exportar PNG o WebP conserva transparencia; JPEG usa fondo blanco. GIF exporta una imagen fija con paleta de hasta 256 colores y transparencia binaria (alfa menor que 128 se vuelve transparente). PPM exporta RGB sobre blanco. También puedes exportar BMP, TGA, TIFF, un icono ICO de hasta 256 píxeles o un PDF de una página del tamaño del lienzo.\n\nQuitar fondo (Editar) separa el sujeto de toda la capa seleccionada con BiRefNet Lite normal, sin conexión. No limita el resultado a la selección. La vista previa muestra la capa aislada sobre cuadros de transparencia; Ver original permite comparar. Aplicar resultado confirma un cambio; Cancelar conserva el original y Deshacer recupera la capa y sus objetos editables. Las capas inferiores pueden verse a través del fondo eliminado. Exporta PNG o WebP para conservar transparencia. La versión normal requiere un sistema de 64 bits y memoria disponible; cierra otras aplicaciones si no puede iniciar.\n\nEliminar con IA permite marcar una zona de la capa activa y reconstruirla con MI-GAN sin conexión. La selección limita la zona; se conserva la transparencia. Generar resultado muestra una vista previa: Aplicar confirma un paso de Deshacer y Cancelar conserva el original. Las zonas con contexto están limitadas a cuatro millones de píxeles; trabaja por partes si son mayores.\n\nEn Ajustes → Curvas de color puedes modificar RGB, rojo, verde, azul y luminosidad con puntos. Cancelar descarta el borrador; Aplicar confirma todas las curvas en un único cambio.\n\nArchivo → Imprimir abre el diálogo de impresión del sistema. El dibujo se ajusta centrado al papel conservando la proporción y los márgenes.\n\nAtajos: Ctrl/Cmd+S guardar; Ctrl/Cmd+O abrir; Ctrl/Cmd+N nuevo; Ctrl/Cmd+Z deshacer; Ctrl/Cmd+Mayús+Z rehacer.\n\nEsta es una prueba de migración. Texto abre el editor de texto: contenido, letra, color, negrita y cursiva. Insertar imagen crea una capa editable; Transformar objeto permite mover, redimensionar, girar, voltear y recortar la imagen o texto activos. Aplicar confirma un solo cambio; Cancelar conserva el documento. Guardar como .vlycore conserva la fuente para volver a editarla. Pintar o aplicar efectos en esa capa la rasteriza; puedes deshacerlo. Pinceles abre las nueve categorías originales. Las selecciones limitan la pintura y pueden combinarse, moverse, copiarse o pegarse. En Línea/curva puedes insertar y arrastrar puntos, crear esquinas y confirmar con Enter o cancelar con Escape. En Tampón marca primero el origen; Alt+clic permite cambiarlo. Dos dedos desplazan y amplían la vista. Efectos incluye desenfoques gaussiano, movimiento, radial y zoom; distorsiones, estilos de ilustración, fotografía, patrones y filtros de objeto. Los generadores reemplazan píxeles de la capa o selección y admiten hasta cuatro millones de píxeles. Suavizar borde alfa y Contorno de objeto detectan los límites mediante la transparencia. Cada efecto se puede deshacer. Las funciones restantes se documentan en el repositorio. No reemplaza todavía al editor oficial.',
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => showLicensePage(
            context: context,
            applicationName: 'Velyntora Drawing',
          ),
          child: const Text('Licencias'),
        ),
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cerrar'),
        ),
      ],
    ),
  );
  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: c,
    builder: (context, _) => CallbackShortcuts(
      bindings: {
        for (final meta in [false, true]) ...{
          SingleActivator(
            LogicalKeyboardKey.keyC,
            control: !meta,
            meta: meta,
          ): () =>
              run(() => editAction('copy')),
          SingleActivator(
            LogicalKeyboardKey.keyX,
            control: !meta,
            meta: meta,
          ): () =>
              run(() => editAction('cut')),
          SingleActivator(
            LogicalKeyboardKey.keyV,
            control: !meta,
            meta: meta,
          ): () =>
              run(() => editAction('paste')),
          SingleActivator(
            LogicalKeyboardKey.keyA,
            control: !meta,
            meta: meta,
          ): () =>
              run(() => editAction('all')),
          SingleActivator(
            LogicalKeyboardKey.keyD,
            control: !meta,
            meta: meta,
          ): () =>
              run(() => editAction('none')),
        },
        const SingleActivator(LogicalKeyboardKey.enter): () =>
            run(c.tool == 'Recortar' ? c.applyCrop : c.finishCurve),
        const SingleActivator(LogicalKeyboardKey.escape): () => run(
          () async { if(c.tool == 'Recortar') { c.cancelCrop(); } else { await (c.hasCurve ? c.curveAction('cancel') : editAction('none')); } },
        ),
        const SingleActivator(LogicalKeyboardKey.delete): () => run(
          () => c.hasCurve ? c.curveAction('remove') : editAction('delete'),
        ),
        const SingleActivator(LogicalKeyboardKey.keyS, control: true): () =>
            run(save),
        const SingleActivator(LogicalKeyboardKey.keyS, meta: true): () =>
            run(save),
        const SingleActivator(LogicalKeyboardKey.keyO, control: true): () =>
            run(open),
        const SingleActivator(LogicalKeyboardKey.keyO, meta: true): () =>
            run(open),
        const SingleActivator(LogicalKeyboardKey.keyN, control: true): () =>
            run(create),
        const SingleActivator(LogicalKeyboardKey.keyN, meta: true): () =>
            run(create),
        const SingleActivator(LogicalKeyboardKey.keyZ, control: true): () =>
            run(() => c.edit('undo')),
        const SingleActivator(LogicalKeyboardKey.keyZ, meta: true): () =>
            run(() => c.edit('undo')),
        const SingleActivator(
          LogicalKeyboardKey.keyZ,
          control: true,
          shift: true,
        ): () =>
            run(() => c.edit('redo')),
        const SingleActivator(
          LogicalKeyboardKey.keyZ,
          meta: true,
          shift: true,
        ): () =>
            run(() => c.edit('redo')),
      },
      child: Focus(
        autofocus: true,
        child: Scaffold(
          body: SafeArea(
            child: Column(
              children: [
                _menuBar(),
                _options(),
                if (busy) const LinearProgressIndicator(minHeight: 2),
                if (c.error != null)
                  Container(
                    color: Theme.of(context).colorScheme.errorContainer,
                    padding: const EdgeInsets.all(8),
                    child: Row(children:[Expanded(child:Text(c.error!)),IconButton(tooltip:'Cerrar mensaje',onPressed:c.clearError,icon:const Icon(Icons.close))]),
                  ),
                Expanded(
                  child: LayoutBuilder(
                    builder: (context, box) {
                      // Large-screen workspace stays identical across operating systems.
                      // A dedicated phone workspace is intentionally deferred, as agreed.
                      final wide = box.maxWidth >= 800;
                      return Row(
                        children: [
                          if (toolsVisible) SizedBox(
                            width: wide ? (box.maxWidth * .142).clamp(200.0, 224.0) : 64,
                            child: _studioPanel(_tools(wide)),
                          ),
                          Expanded(
                            child: AbsorbPointer(
                              absorbing: busy,
                              child: DrawingCanvas(
                                key: canvasKey,
                                controller: c,
                                showZoomControls: false,
                              ),
                            ),
                          ),
                          if (wide && layersVisible) ...[
                            SizedBox(
                              width: box.maxWidth >= 1200 ? (box.maxWidth * .218).clamp(280.0, 340.0) : 248,
                              child: _studioPanel(_layers()),
                            ),
                          ],
                        ],
                      );
                    },
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    ),
  );
  Widget _studioPanel(Widget child) => Container(
    clipBehavior: Clip.antiAlias,
    decoration: BoxDecoration(
      color: StudioTheme.panel,
      border: Border.all(color: StudioTheme.border),
      borderRadius: BorderRadius.circular(12),
    ),
    child: child,
  );
  Widget _menuBar() => Container(
    decoration: const BoxDecoration(
      color: StudioTheme.panel,
      border: Border(bottom: BorderSide(color: StudioTheme.border)),
    ),
    padding: const EdgeInsets.symmetric(vertical: 8),
    child: Row(
      children: [
        IconButton(key:const Key('toggle-tools'),tooltip:toolsVisible?'Ocultar herramientas':'Mostrar herramientas',onPressed:()=>setState(()=>toolsVisible=!toolsVisible),icon:Icon(toolsVisible?Icons.menu_open:Icons.menu)),
        Expanded(child: _menus()),
        if (c.dirty)
          Tooltip(
            message: 'Cambios sin guardar: ${c.title}',
            child: const Icon(
              Icons.circle,
              size: 6,
              color: StudioTheme.primary,
            ),
          ),
        if (c.historyError != null || c.recoveryError != null)
          Tooltip(
            message: c.historyError ?? c.recoveryError!,
            child: const Icon(Icons.warning_amber, size: 18),
          ),
        IconButton(
          tooltip: 'Deshacer',
          onPressed: c.canUndo && !busy
              ? () => run(() => c.edit('undo'))
              : null,
          icon: const Icon(Icons.undo),
        ),
        IconButton(
          tooltip: 'Rehacer',
          onPressed: c.canRedo && !busy
              ? () => run(() => c.edit('redo'))
              : null,
          icon: const Icon(Icons.redo),
        ),
        if (MediaQuery.sizeOf(context).width >= 900)
          ValueListenableBuilder<double>(
            valueListenable: c.viewZoom,
            builder: (_, percent, _) => PopupMenuButton<int>(
              tooltip: 'Zoom del lienzo',
              onSelected: (value) {
                if (value == 0) {
                  canvasKey.currentState?.fitView();
                } else {
                  canvasKey.currentState?.setViewPercent(value.toDouble());
                }
              },
              itemBuilder: (_) => [
                const PopupMenuItem(value: 0, child: Text('Encajar lienzo')),
                for (final value in [25, 50, 75, 100, 150, 200])
                  PopupMenuItem(value: value, child: Text('$value %')),
              ],
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 9,
                ),
                margin: const EdgeInsets.symmetric(horizontal: 16),
                decoration: BoxDecoration(
                  border: Border.all(color: StudioTheme.border),
                  borderRadius: BorderRadius.circular(8),
                ),
                child: Row(
                  children: [
                    const Icon(Icons.search, size: 19),
                    const SizedBox(width: 8),
                    Text('${percent.round()} %'),
                    const Icon(Icons.expand_more, size: 18),
                  ],
                ),
              ),
            ),
          ),
        if (MediaQuery.sizeOf(context).width < 900 || !layersVisible)
          IconButton(
            tooltip: 'Mostrar u ocultar capas',
            onPressed: toggleLayers,
            icon: const Icon(Icons.layers_outlined),
          ),
        Padding(
          padding: const EdgeInsets.only(left: 8, right: 12),
          child: FilledButton.icon(
            onPressed: busy ? null : () => run(save),
            icon: const Icon(Icons.save_outlined, size: 19),
            label: const Text('Guardar'),
          ),
        ),
      ],
    ),
  );
  void toggleLayers() {
    if (MediaQuery.sizeOf(context).width >= 800) {
      setState(() => layersVisible = !layersVisible);
    } else {
      showModalBottomSheet<void>(
        context: context,
        isScrollControlled: true,
        builder: (_) => SafeArea(
          child: SizedBox(
            height: MediaQuery.sizeOf(context).height * .8,
            child: ListenableBuilder(
              listenable: c,
              builder: (_, _) => _layers(),
            ),
          ),
        ),
      );
    }
  }

  Widget _menus() => Container(
    width: double.infinity,
    alignment: Alignment.centerLeft,
    color: StudioTheme.panel,
    child: SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      child: Row(
        children: [
          PopupMenuButton<String>(
            tooltip: 'Archivo',
            child: const Padding(
              padding: EdgeInsets.symmetric(horizontal: 18, vertical: 10),
              child: Text('Archivo'),
            ),
            onSelected: (v) => run(
              () => switch (v) {
                'new' => create(),
                'home' => returnHome(),
                'print' => printCurrent(),
                'open' => open(),
                'save' => save(),
                'place' => placeImage(),
                'text' => insertText(),
                'jpeg' ||
                'webp' ||
                'bmp' ||
                'tga' ||
                'ico' ||
                'pdf' ||
                'tiff' ||
                'ora' ||
                'gif' ||
                'ppm' => save(format: v),
                _ => save(png: true),
              },
            ),
            itemBuilder: (_) => [
              if (widget.onHome != null)
                const PopupMenuItem(
                  value: 'home',
                  child: Text('Volver a Inicio'),
                ),
              const PopupMenuItem(
                value: 'new',
                child: Text('Crear ilustración'),
              ),
              const PopupMenuItem(
                value: 'open',
                child: Text('Abrir imagen o proyecto'),
              ),
              const PopupMenuItem(
                value: 'place',
                child: Text('Insertar imagen como capa editable'),
              ),
              const PopupMenuItem(
                value: 'text',
                child: Text('Insertar texto editable'),
              ),
              const PopupMenuItem(
                value: 'save',
                child: Text('Guardar proyecto'),
              ),
              const PopupMenuItem(value: 'print', child: Text('Imprimir')),
              const PopupMenuItem(value: 'png', child: Text('Exportar PNG')),
              for (final item in [
                'JPEG',
                'WebP',
                'BMP',
                'TGA',
                'ICO',
                'PDF',
                'TIFF',
                'ORA',
                'GIF',
                'PPM',
              ])
                PopupMenuItem(
                  value: item.toLowerCase(),
                  child: Text('Exportar $item'),
                ),
            ],
          ),
          PopupMenuButton<String>(
            tooltip: 'Edición',
            child: const Padding(
              padding: EdgeInsets.symmetric(horizontal: 18, vertical: 10),
              child: Text('Edición'),
            ),
            onSelected: (value) => run(() => value=='background'?removeBackground():editAction(value)),
            itemBuilder: (_) => const [
              PopupMenuItem(value:'background',child:Text('Quitar fondo de imagen')),
              PopupMenuDivider(),
              PopupMenuItem(value: 'copy', child: Text('Copiar selección')),
              PopupMenuItem(value: 'cut', child: Text('Cortar selección')),
              PopupMenuItem(value: 'paste', child: Text('Pegar')),
              PopupMenuItem(value: 'delete', child: Text('Borrar selección')),
              PopupMenuItem(value: 'all', child: Text('Seleccionar todo')),
              PopupMenuItem(value: 'none', child: Text('Quitar selección')),
              PopupMenuItem(value: 'invert', child: Text('Invertir selección')),
              PopupMenuItem(
                value: 'flip_h',
                child: Text('Voltear horizontalmente'),
              ),
              PopupMenuItem(
                value: 'flip_v',
                child: Text('Voltear verticalmente'),
              ),
              PopupMenuItem(
                value: 'rotate_cw',
                child: Text('Girar 90° derecha'),
              ),
              PopupMenuItem(
                value: 'rotate_ccw',
                child: Text('Girar 90° izquierda'),
              ),
            ],
          ),
          PopupMenuButton<String>(
            tooltip: 'Imagen',
            child: const Padding(
              padding: EdgeInsets.symmetric(horizontal: 18, vertical: 10),
              child: Text('Imagen'),
            ),
            onSelected: (action) => run(() {
              if (action.startsWith('adjust:')) {
                return adjustment(action.substring(7));
              }
              if (action.startsWith('effect:')) {
                final value = action.substring(7);
                return effectFamilies.containsKey(value)
                    ? advancedEffect(value)
                    : effect(int.parse(value));
              }
              return dimensions(action);
            }),
            itemBuilder: (_) => [
              const PopupMenuItem(
                value: 'resize_image',
                child: Text('Tamaño de imagen'),
              ),
              const PopupMenuItem(
                value: 'resize_canvas',
                child: Text('Tamaño del lienzo'),
              ),
              PopupMenuItem(
                value: 'crop_selection',
                enabled: c.hasSelection,
                child: const Text('Recortar a selección (todas las capas)'),
              ),
              const PopupMenuDivider(),
              const PopupMenuItem(
                enabled: false,
                child: Text('Ajustes de imagen'),
              ),
              for (final entry in adjustmentNames.entries)
                PopupMenuItem(
                  value: 'adjust:${entry.key}',
                  child: Text(entry.value),
                ),
              const PopupMenuDivider(),
              const PopupMenuItem(
                enabled: false,
                child: Text('Filtros y efectos'),
              ),
              for (var i = 0; i < effectNames.length; i++)
                PopupMenuItem(value: 'effect:$i', child: Text(effectNames[i])),
              for (final entry in effectFamilies.entries)
                PopupMenuItem(
                  value: 'effect:${entry.key}',
                  child: Text(entry.value),
                ),
            ],
          ),
          TextButton(onPressed: help, child: const Text('Ayuda')),
        ],
      ),
    ),
  );
  Widget _cropOptions() => Container(
    color:StudioTheme.panel,padding:const EdgeInsets.symmetric(horizontal:16,vertical:8),
    child:SingleChildScrollView(scrollDirection:Axis.horizontal,child:Row(children:[
      const Icon(Icons.crop),const SizedBox(width:8),
      Text(c.cropRect==null?'Arrastra en el lienzo para marcar el recorte':'${c.cropRect!.width.ceil()} × ${c.cropRect!.height.ceil()} px · Arrastra los bordes para ajustar'),
      const SizedBox(width:16),TextButton(onPressed:c.cancelCrop,child:const Text('Cancelar recorte')),
      FilledButton(onPressed:c.cropRect!=null && c.cropRect!.width>=1 && c.cropRect!.height>=1?()=>run(c.applyCrop):null,child:const Text('Aplicar recorte')),
    ])),
  );
  Widget _options() => c.tool=='Recortar'?_cropOptions():Container(
    width: double.infinity,
    alignment: Alignment.centerLeft,
    decoration: const BoxDecoration(
      color: StudioTheme.panel,
      border: Border(bottom: BorderSide(color: StudioTheme.border)),
    ),
    padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 10),
    child: SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      child: Row(
        children: [
          Text(c.tool, style: const TextStyle(fontWeight: FontWeight.w600)),
          const SizedBox(width: 12),
          if (outlineShapeTools.contains(c.tool)) const Text('Sin relleno'),
          if (figureTools.contains(c.tool) && c.tool != 'Degradado' && !outlineShapeTools.contains(c.tool)) const Text('Con relleno'),
          if (c.retainedObject != null)
            TextButton(
              onPressed: () => run(editObject),
              child: Text(
                c.retainedObject!['text'] == null
                    ? 'Editar imagen'
                    : 'Editar texto',
              ),
            ),
          if (c.tool == 'Pincel')
            OutlinedButton(
              key: const Key('active-brush-selector'),
              onPressed: brushes,
              child: Row(
                children: [
                  Tooltip(
                    message: c.brushName,
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(maxWidth: 210),
                      child: Text(
                        c.brushName,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                  ),
                  const SizedBox(width: 10),
                  const Icon(Icons.expand_more, size: 20),
                ],
              ),
            ),
          const SizedBox(width: 20),
          if (selectionTools.containsKey(c.tool) || c.tool == 'Varita')
            DropdownButton<String>(
              value: c.selectionMode,
              items: const [
                DropdownMenuItem(value: 'replace', child: Text('Reemplazar')),
                DropdownMenuItem(value: 'add', child: Text('Añadir')),
                DropdownMenuItem(value: 'subtract', child: Text('Restar')),
                DropdownMenuItem(value: 'intersect', child: Text('Intersecar')),
              ],
              onChanged: (value) {
                if (value != null) {
                  c.selectionMode = value;
                  c.settings();
                }
              },
            ),
          if (c.tool == 'Tampón')
            const Text(' · Primer toque o Alt+clic: origen'),
          if (c.hasCurve) ...[
            IconButton(
              tooltip: 'Confirmar curva',
              onPressed: () => run(c.finishCurve),
              icon: const Icon(Icons.check),
            ),
            IconButton(
              tooltip: 'Cancelar curva',
              onPressed: () => run(() => c.curveAction('cancel')),
              icon: const Icon(Icons.close),
            ),
            if (c.curvePointKind != null) ...[
              TextButton(
                onPressed: () => run(
                  () => c.curveAction(
                    c.curvePointKind == 'corner' ? 'smooth' : 'corner',
                  ),
                ),
                child: Text(
                  c.curvePointKind == 'corner'
                      ? 'Suavizar punto'
                      : 'Crear esquina',
                ),
              ),
              IconButton(
                tooltip: 'Eliminar punto interior',
                onPressed: () => run(() => c.curveAction('remove')),
                icon: const Icon(Icons.remove_circle_outline),
              ),
            ],
          ],
          const SizedBox(width: 16),
          if ([
            'Pincel',
            'Lápiz',
            'Borrador',
            'Línea/curva',
            'Tampón',
            'Recoloración',
            'Triángulo',
            'Rectángulo redondeado',
            'Forma libre',
            'Rectángulo',
            'Elipse',
          ].contains(c.tool)) ...[
            Text(outlineShapeTools.contains(c.tool)?'Grosor':'Tamaño'),
            SizedBox(
              width: 142,
              child: Slider(
                min: 1,
                max: outlineShapeTools.contains(c.tool)?100:300,
                value: outlineShapeTools.contains(c.tool)?c.shapeWidth:c.size,
                onChanged: (n) { if(outlineShapeTools.contains(c.tool)) { c.shapeWidth=n; c.settings(); } else { c.settings(width:n); } },
              ),
            ),
            _valueChip('${(outlineShapeTools.contains(c.tool)?c.shapeWidth:c.size).round()} px'),
          ],
          const SizedBox(width: 20),
          const Text('Opacidad'),
          SizedBox(
            width: 142,
            child: Slider(
              value: c.opacity,
              onChanged: (n) => c.settings(alpha: n),
            ),
          ),
          _valueChip('${(c.opacity * 100).round()} %'),
          if (['Pincel', 'Lápiz', 'Borrador'].contains(c.tool)) ...[
            const SizedBox(width: 24),
            const Text('Flujo'),
            SizedBox(
              width: 142,
              child: Slider(
                value: c.flow,
                onChanged: (v) {
                  c.flow = v;
                  c.settings();
                },
              ),
            ),
            _valueChip('${(c.flow * 100).round()} %'),
          ],
          const SizedBox(width: 20),
          IconButton(
            tooltip: 'Elegir color',
            onPressed: colorDialog,
            icon: Container(
              width: 28,
              height: 28,
              decoration: BoxDecoration(
                color: c.color,
                shape: BoxShape.circle,
                border: Border.all(color: StudioTheme.border),
              ),
            ),
          ),
          IconButton(
            tooltip: 'Cuentagotas',
            onPressed: () => c.settings(selected: 'Cuentagotas'),
            icon: const Icon(Icons.colorize_outlined),
          ),
          IconButton(
            tooltip: 'Pinceles y ajustes',
            onPressed: brushes,
            icon: const Icon(Icons.tune),
          ),
          if (['Cubeta', 'Varita', 'Recoloración'].contains(c.tool)) ...[
            const SizedBox(width: 16),
            const Text('Tolerancia'),
            SizedBox(
              width: 142,
              child: Slider(
                min: 0,
                max: 255,
                value: c.tolerance,
                onChanged: (v) {
                  c.tolerance = v;
                  c.settings();
                },
              ),
            ),
            Text('${c.tolerance.round()}'),
          ],
        ],
      ),
    ),
  );
  Widget _valueChip(String label) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
    decoration: BoxDecoration(
      color: StudioTheme.canvasSurround,
      borderRadius: BorderRadius.circular(8),
    ),
    child: Text(label, style: const TextStyle(fontSize: 13)),
  );

  void selectTool(String name) {
    if (name == 'Recortar') {
      run(c.startCrop);
    } else if (name == 'Eliminar con IA') {
      run(() async {
        await c.finishCurve();
        if (!mounted) return;
        await showDialog<void>(
          context: context,
          barrierDismissible: false,
          builder: (_) => AiDialog(controller: c),
        );
      });
    } else if (name == 'Texto') {
      run(insertText);
    } else if (name == 'Transformar objeto') {
      run(editObject);
    } else {
      c.settings(selected: name);
    }
  }

  Widget _toolRow(
    String label,
    IconData icon,
    double height, {
    VoidCallback? onTap,
    bool selected = false,
  }) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 1),
    child: Material(
      color: selected ? StudioTheme.selection : Colors.transparent,
      borderRadius: BorderRadius.circular(7),
      child: InkWell(
        onTap: busy ? null : onTap,
        borderRadius: BorderRadius.circular(7),
        child: SizedBox(
          height: height,
          child: Row(
            children: [
              const SizedBox(width: 10),
              Icon(
                icon,
                size: 21,
                color: selected
                    ? StudioTheme.primary
                    : StudioTheme.secondaryText,
              ),
              const SizedBox(width: 14),
              Expanded(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 16,
                    fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                    color: selected ? StudioTheme.primary : StudioTheme.text,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    ),
  );
  Widget _toolPopup(
    String label,
    IconData icon,
    double height,
    List<(String, String)> entries,
    void Function(String) action,
  ) => PopupMenuButton<String>(
    tooltip: label,
    onSelected: action,
    itemBuilder: (_) => [
      for (final item in entries)
        PopupMenuItem(value: item.$1, child: Text(item.$2)),
    ],
    child: _toolRow(label, icon, height),
  );
  Widget _nativeTool(String name,double row) => _toolRow(
    name=='Cubeta'?'Relleno':name,tools.firstWhere((t)=>t.$1==name).$2,row,
    selected:c.tool==name,onTap:()=>selectTool(name));
  Widget _sectionHeader(String name,{bool nested=false}) => InkWell(
    key:Key('section-$name'),onTap:()=>setState(() {if(!collapsedGroups.remove(name)) collapsedGroups.add(name);}),
    child:Padding(padding:EdgeInsets.fromLTRB(nested?14:20,8,10,8),child:Row(children:[
      Expanded(child:Text(name,style:TextStyle(fontSize:nested?13:17,fontWeight:FontWeight.w700))),
      Icon(collapsedGroups.contains(name)?Icons.expand_more:Icons.expand_less,size:18),
    ])),
  );
  Widget _tools(bool wide) => Material(
    color: StudioTheme.panel,
    child: LayoutBuilder(
      builder: (context, bounds) {
        if (!wide) {
          return ListView(
            children: [
              for (final t in tools)
                IconButton(
                  tooltip: t.$1,
                  onPressed: () => selectTool(t.$1),
                  icon: Icon(
                    t.$2,
                    color: c.tool == t.$1 ? StudioTheme.primary : null,
                  ),
                ),
            ],
          );
        }
        const row = 38.0;
        return ListView(
          key: const Key('tool-list'),
          padding: const EdgeInsets.symmetric(vertical: 8),
          children: [
            for (final group in ['Dibujar', 'Editar', 'Organizar']) ...[
              if (group != 'Dibujar')
                const Padding(
                  padding: EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                  child: Divider(height: 1),
                ),
              _sectionHeader(group),
              if (!collapsedGroups.contains(group)) ...[
                if (group == 'Dibujar') ...[
                  for(final name in ['Pincel','Lápiz','Borrador','Cubeta','Degradado','Cuentagotas','Línea/curva']) _nativeTool(name,row),
                  _toolRow('Aerógrafo',Icons.air,row,onTap:()=>run(() async {
                    final preset=c.presets.where((p)=>(p['name'] as String).toLowerCase().contains('airbrush')).firstOrNull;
                    if(preset!=null) { await c.chooseBrush(preset['id'] as int); } else { await brushes(); }
                  })),
                  for(final filled in [false,true]) ...[
                    _sectionHeader(filled?'Figuras con relleno':'Figuras sin relleno',nested:true),
                    if(!collapsedGroups.contains(filled?'Figuras con relleno':'Figuras sin relleno'))
                      for(final name in (filled?['Rectángulo relleno','Elipse rellena','Triángulo relleno','Rectángulo redondeado relleno','Forma libre rellena']:outlineShapeTools)) _nativeTool(name,row),
                  ],
                ],
                if (group == 'Editar') ...[
                  _toolRow('Quitar fondo',Icons.auto_awesome,row,onTap:()=>run(removeBackground)),
                  for(final name in toolGroups.firstWhere((g)=>g.$1=='Editar').$2) _nativeTool(name,row),
                  _toolRow(
                    'Recortar',
                    Icons.crop,
                    row,
                    selected: c.tool == 'Recortar',
                    onTap: () => run(c.startCrop),
                  ),
                  _toolPopup('Ajustar', Icons.tune, row, [
                    for (final e in adjustmentNames.entries) (e.key, e.value),
                  ], (v) => run(() => adjustment(v))),
                  _toolPopup(
                    'Filtros',
                    Icons.filter_vintage_outlined,
                    row,
                    [
                      for (var i = 0; i < effectNames.length; i++)
                        ('$i', effectNames[i]),
                      for (final e in effectFamilies.entries) (e.key, e.value),
                    ],
                    (v) => run(
                      () => effectFamilies.containsKey(v)
                          ? advancedEffect(v)
                          : effect(int.parse(v)),
                    ),
                  ),
                ],
                if (group == 'Organizar') ...[
                  for(final name in toolGroups.firstWhere((g)=>g.$1=='Organizar').$2) _nativeTool(name,row),
                  _toolPopup(
                    'Transformar',
                    Icons.transform,
                    row,
                    [
                      ('object', 'Texto o imagen editable'),
                      ('flip_h', 'Voltear horizontalmente'),
                      ('flip_v', 'Voltear verticalmente'),
                      ('rotate_cw', 'Girar 90° derecha'),
                      ('rotate_ccw', 'Girar 90° izquierda'),
                    ],
                    (v) =>
                        run(() => v == 'object' ? editObject() : editAction(v)),
                  ),
                  _toolPopup('Alinear', Icons.align_horizontal_left, row, [
                    ('left', 'Selección a la izquierda'),
                    ('center', 'Centrar selección horizontalmente'),
                    ('right', 'Selección a la derecha'),
                    ('top', 'Selección arriba'),
                    ('middle', 'Centrar selección verticalmente'),
                    ('bottom', 'Selección abajo'),
                  ], (v) => run(() => alignSelection(v))),
                ],
              ],
            ],
          ],
        );
      },
    ),
  );

  Future<void> alignSelection(String alignment) async {
    final b = (c.selection?['bounds'] as List?)?.cast<num>();
    if (b == null) {
      throw StateError('Selecciona el área que quieres alinear.');
    }
    final dx = switch (alignment) {
      'left' => -b[0].toInt(),
      'center' => ((c.width - b[2] - b[0]) / 2).round(),
      'right' => c.width - b[2].toInt(),
      _ => 0,
    };
    final dy = switch (alignment) {
      'top' => -b[1].toInt(),
      'middle' => ((c.height - b[3] - b[1]) / 2).round(),
      'bottom' => c.height - b[3].toInt(),
      _ => 0,
    };
    await c.edit('move', {'dx': dx, 'dy': dy, 'pixels': true});
  }

  Widget _layers() => Material(
    color: StudioTheme.panel,
    child: Column(
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 14, 8, 12),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  'Capas (${c.layers.length})',
                  style: const TextStyle(
                    fontSize: 18,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
              IconButton(
                tooltip: 'Mostrar u ocultar capas',
                onPressed: toggleLayers,
                icon: const Icon(Icons.expand_less, size: 20),
              ),
            ],
          ),
        ),
        const Padding(
          padding: EdgeInsets.symmetric(horizontal: 14),
          child: Divider(height: 1),
        ),
        const SizedBox(height: 12),
        if (c.layers.isNotEmpty)
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12),
            child: Row(
              children: [
                Expanded(
                  child: DropdownButtonHideUnderline(
                    child: DropdownButton<int>(
                      isExpanded: true,
                      value: c.layers[c.active]['mode'] as int,
                      items: [
                        for (var i = 0; i < blendNames.length; i++)
                          DropdownMenuItem(
                            value: i,
                            child: Text(
                              blendNames[i],
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(fontSize: 13),
                            ),
                          ),
                      ],
                      onChanged: (v) {
                        if (v != null) {
                          run(() => c.layer('mode', c.active, v));
                        }
                      },
                    ),
                  ),
                ),
                const SizedBox(width: 10),
                const Text('Opacidad', style: TextStyle(fontSize: 13)),
                const SizedBox(width: 8),
                SizedBox(
                  width: 64,
                  child: TextFormField(
                    key: ValueKey(
                      '${c.active}:${c.layers[c.active]['opacity']}',
                    ),
                    initialValue:
                        '${((c.layers[c.active]['opacity'] as num) * 100).round()}',
                    keyboardType: TextInputType.number,
                    decoration: const InputDecoration(
                      suffixText: '%',
                      isDense: true,
                      border: OutlineInputBorder(),
                      contentPadding: EdgeInsets.all(8),
                    ),
                    onFieldSubmitted: (s) {
                      final v = double.tryParse(s);
                      if (v != null) {
                        run(
                          () => c.layer(
                            'opacity',
                            c.active,
                            v.clamp(0, 100) / 100,
                          ),
                        );
                      }
                    },
                  ),
                ),
              ],
            ),
          ),
        const SizedBox(height: 10),
        Expanded(
          child: ReorderableListView.builder(
            buildDefaultDragHandles: false,
            onReorderItem: (old, next) {
              run(
                () => c.layer(
                  'reorder',
                  c.layers.length - 1 - old,
                  c.layers.length - 1 - next,
                ),
              );
            },
            itemCount: c.layers.length,
            itemBuilder: (_, row) {
              final i = c.layers.length - 1 - row;
              return Padding(
                key: ValueKey('layer-$i'),
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                child: Material(
                  color: i == c.active
                      ? StudioTheme.selection
                      : Colors.transparent,
                  borderRadius: BorderRadius.circular(7),
                  child: InkWell(
                    onTap: () => run(
                      () =>
                          c.command('layer', {'action': 'select', 'index': i}),
                    ),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 4,
                        vertical: 8,
                      ),
                      child: Row(
                        children: [
                          ReorderableDragStartListener(
                            index: row,
                            child: const Icon(
                              Icons.drag_indicator,
                              size: 15,
                              color: StudioTheme.secondaryText,
                            ),
                          ),
                          IconButton(
                            tooltip: 'Visibilidad',
                            constraints: const BoxConstraints.tightFor(
                              width: 30,
                              height: 40,
                            ),
                            padding: EdgeInsets.zero,
                            onPressed: () => run(
                              () => c.layer(
                                'visible',
                                i,
                                c.layers[i]['visible'] != true,
                              ),
                            ),
                            icon: Icon(
                              c.layers[i]['visible'] == true
                                  ? Icons.visibility_outlined
                                  : Icons.visibility_off_outlined,
                              size: 19,
                            ),
                          ),
                          Container(
                            padding: const EdgeInsets.all(1),
                            decoration: BoxDecoration(
                              border: Border.all(
                                color: i == c.active ? StudioTheme.primary : StudioTheme.border,
                              ),
                              borderRadius: BorderRadius.circular(6),
                            ),
                            child: LayerThumbnail(controller: c, index: i),
                          ),
                          const SizedBox(width: 10),
                          Expanded(
                            child: Text(
                              c.layers[i]['name'] as String,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(fontSize: 15),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              );
            },
          ),
        ),
        const Padding(
          padding: EdgeInsets.symmetric(horizontal: 14),
          child: Divider(height: 1),
        ),
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: [
            IconButton(
              tooltip: 'Añadir capa',
              onPressed: () => run(() => c.layer('add', c.active)),
              icon: const Icon(Icons.add),
            ),
            IconButton(
              tooltip: 'Duplicar',
              onPressed: () => run(() => c.layer('duplicate', c.active)),
              icon: const Icon(Icons.copy_outlined),
            ),
            IconButton(
              tooltip: 'Insertar imagen como capa',
              onPressed: () => run(placeImage),
              icon: const Icon(Icons.folder_open),
            ),
            IconButton(
              tooltip: 'Eliminar capa',
              onPressed: c.layers.length > 1
                  ? () => run(() => c.layer('remove', c.active))
                  : null,
              icon: const Icon(Icons.delete_outline),
            ),
            PopupMenuButton<String>(
              tooltip: 'Más acciones de capa',
              icon: const Icon(Icons.more_horiz),
              onSelected: (v) => run(
                () => switch (v) {
                  'rename' => renameLayer(),
                  'object' => editObject(),
                  'rasterize_object' => c.edit(v),
                  _ => c.layer(v, c.active),
                },
              ),
              itemBuilder: (_) => [
                const PopupMenuItem(
                  value: 'rename',
                  child: Text('Renombrar capa'),
                ),
                PopupMenuItem(
                  value: 'up',
                  enabled: c.active + 1 < c.layers.length,
                  child: const Text('Subir'),
                ),
                PopupMenuItem(
                  value: 'down',
                  enabled: c.active > 0,
                  child: const Text('Bajar'),
                ),
                PopupMenuItem(
                  value: 'merge_down',
                  enabled: c.active > 0,
                  child: const Text('Combinar con inferior'),
                ),
                if (c.retainedObject != null) ...[
                  const PopupMenuItem(
                    value: 'object',
                    child: Text('Editar texto o imagen'),
                  ),
                  const PopupMenuItem(
                    value: 'rasterize_object',
                    child: Text('Rasterizar objeto'),
                  ),
                ],
              ],
            ),
          ],
        ),
      ],
    ),
  );
}

const palette = <Color>[
  Color(0xff000000),
  Color(0xffffffff),
  Color(0xff808080),
  Color(0xffc0c0c0),
  Color(0xffff0000),
  Color(0xffff8000),
  Color(0xffffff00),
  Color(0xff00a050),
  Color(0xff00ffff),
  Color(0xff0080ff),
  Color(0xff0000ff),
  Color(0xff8000ff),
  Color(0xffff00ff),
  Color(0xff804020),
  Color(0xffffc0a0),
  Color(0xff9ce8d5),
];

const blendNames = [
  'Normal',
  'Multiplicar',
  'Subexponer color',
  'Sobreexponer color',
  'Superponer',
  'Diferencia',
  'Aclarar',
  'Oscurecer',
  'Trama',
  'XOR',
  'Luz fuerte',
  'Luz suave',
  'Color',
  'Luminosidad',
  'Tono',
  'Saturación',
];

const adjustmentNames = <String, String>{
  'brightness': 'Brillo y contraste',
  'grayscale': 'Escala de grises',
  'invert': 'Invertir colores',
  'sepia': 'Sepia',
  'hsl': 'Tono, saturación y luminosidad',
  'levels': 'Niveles',
  'auto_levels': 'Niveles automáticos',
  'posterize': 'Posterizar',
  'curves': 'Curvas de color',
};

const effectNames = [
  'Desenfoque',
  'Enfocar',
  'Detectar bordes',
  'Relieve',
  'Pixelar',
  'Ruido',
  'Viñeta',
];

/// Every tool belongs to exactly one discoverable group; engine identifiers stay unchanged.
const toolGroups = <(String, List<String>)>[
  (
    'Dibujar',
    [
      'Pincel',
      'Lápiz',
      'Borrador',
      'Cubeta',
      'Degradado',
      'Cuentagotas',
      'Línea/curva',
      'Rectángulo',
      'Elipse',
      'Triángulo',
      'Rectángulo redondeado',
      'Forma libre',
      'Rectángulo relleno',
      'Elipse rellena',
      'Triángulo relleno',
      'Rectángulo redondeado relleno',
      'Forma libre rellena',
    ],
  ),
  (
    'Editar',
    [
      'Selección rectangular',
      'Selección elíptica',
      'Lazo',
      'Varita',
      'Tampón',
      'Recoloración',
      'Eliminar con IA',
    ],
  ),
  (
    'Organizar',
    [
      'Texto',
      'Transformar objeto',
      'Mover selección',
      'Mover píxeles',
      'Zoom',
      'Desplazar',
    ],
  ),
];

const shapeTools = <String>{
  'Rectángulo',
  'Elipse',
  'Triángulo',
  'Rectángulo redondeado',
  'Forma libre',
  'Rectángulo relleno',
  'Elipse rellena',
  'Triángulo relleno',
  'Rectángulo redondeado relleno',
  'Forma libre rellena',
};
