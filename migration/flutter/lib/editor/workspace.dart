import 'dart:async';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'canvas.dart';
import 'controller.dart';

const tools = <(String, IconData)>[
  ('Pincel', Icons.brush),
  ('Lápiz', Icons.edit),
  ('Borrador', Icons.auto_fix_normal),
  ('Cubeta', Icons.format_color_fill),
  ('Degradado', Icons.gradient),
  ('Cuentagotas', Icons.colorize),
  ('Línea', Icons.horizontal_rule),
  ('Rectángulo', Icons.crop_square),
  ('Elipse', Icons.circle_outlined),
  ('Desplazar', Icons.pan_tool),
];

class Workspace extends StatefulWidget {
  const Workspace({super.key, required this.controller});
  final EditorController controller;
  @override
  State<Workspace> createState() => _WorkspaceState();
}

class _WorkspaceState extends State<Workspace> {
  EditorController get c => widget.controller;
  bool busy = false;
  Future<void> run(Future<void> Function() action) async {
    if (busy) return;
    setState(() => busy = true);
    try {
      await action();
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(e.toString())));
      }
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  Future<bool> discard() async {
    if (!c.dirty) return true;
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

  Future<void> create() async {
    final w = TextEditingController(text: '1200'),
        h = TextEditingController(text: '900');
    final result = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Crear ilustración'),
        content: SizedBox(
          width: 340,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Text('Dimensiones en píxeles · máximo 6000 por lado'),
              TextField(
                controller: w,
                keyboardType: TextInputType.number,
                decoration: const InputDecoration(labelText: 'Anchura'),
              ),
              TextField(
                controller: h,
                keyboardType: TextInputType.number,
                decoration: const InputDecoration(labelText: 'Altura'),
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
            child: const Text('Crear'),
          ),
        ],
      ),
    );
    if (result == true && await discard()) {
      await c.create(int.tryParse(w.text) ?? 0, int.tryParse(h.text) ?? 0);
    }
    w.dispose();
    h.dispose();
  }

  Future<void> open() async {
    final file = await FilePicker.pickFile();
    if (file == null) return;
    if (!await discard()) return;
    final bytes = await file.readAsBytes();
    if (file.name.toLowerCase().endsWith('.vlycore')) {
      await c.open(bytes, file.name);
    } else {
      await c.importImage(bytes, file.name);
    }
  }

  Future<void> save({bool png = false}) async {
    final bytes = png ? await c.png() : await c.save();
    final name = png ? 'dibujo.png' : 'dibujo.vlycore';
    final uri = await FilePicker.saveFile(
      fileName: name,
      bytes: bytes,
      mimeType: png ? 'image/png' : 'application/octet-stream',
    );
    if (uri != null) {
      if (!png) c.saved(uri.pathSegments.last);
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(const SnackBar(content: Text('Archivo guardado')));
      }
    }
  }

  Future<void> colorDialog() async {
    final hex = TextEditingController(
      text: c.color.toARGB32().toRadixString(16).padLeft(8, '0').substring(2),
    );
    final value = await showDialog<int>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Color'),
        content: SizedBox(
          width: 320,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Wrap(
                spacing: 8,
                runSpacing: 8,
                children: palette
                    .map(
                      (color) => InkWell(
                        onTap: () => Navigator.pop(context, color.toARGB32()),
                        child: Container(width: 34, height: 34, color: color),
                      ),
                    )
                    .toList(),
              ),
              TextField(
                controller: hex,
                decoration: const InputDecoration(
                  labelText: 'HEX · RRGGBB',
                  prefixText: '#',
                ),
                maxLength: 6,
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('Cancelar'),
          ),
          FilledButton(
            onPressed: () {
              final n = int.tryParse(hex.text, radix: 16);
              if (n != null && hex.text.length == 6) {
                Navigator.pop(context, 0xff000000 | n);
              }
            },
            child: const Text('Aplicar'),
          ),
        ],
      ),
    );
    if (value != null) c.settings(ink: Color(value));
    hex.dispose();
  }

  void help() => showDialog<void>(
    context: context,
    builder: (context) => AlertDialog(
      title: const Text('Ayuda · área de trabajo'),
      content: const SingleChildScrollView(
        child: Text(
          'Elige una herramienta a la izquierda y dibuja en el lienzo central.\n\nPincel y lápiz pintan; el borrador elimina píxeles de la capa activa. La cubeta rellena zonas conectadas según la tolerancia. Las figuras se trazan arrastrando entre dos puntos. El degradado va del color actual a transparente.\n\nEn Capas puedes añadir, ocultar, duplicar, cambiar opacidad y orden. La capa superior se dibuja encima.\n\nUsa la rueda del ratón para acercar o alejar y la herramienta Desplazar para mover la vista. Los botones inferiores permiten encajar el lienzo. El lápiz digital utiliza la presión disponible.\n\nGuarda como proyecto .vlycore para conservar capas. Exportar PNG crea una imagen.\n\nAtajos: Ctrl/Cmd+S guardar; Ctrl/Cmd+O abrir; Ctrl/Cmd+N nuevo; Ctrl/Cmd+Z deshacer; Ctrl/Cmd+Mayús+Z rehacer.\n\nEsta es una prueba de migración. Las herramientas avanzadas pendientes se documentan en el repositorio. No reemplaza todavía al editor oficial.',
        ),
      ),
      actions: [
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
                    color: const Color(0xff663333),
                    padding: const EdgeInsets.all(8),
                    child: Text(c.error!),
                  ),
                Expanded(
                  child: LayoutBuilder(
                    builder: (context, box) {
                      // Large-screen workspace stays identical across operating systems.
                      // A dedicated phone workspace is intentionally deferred, as agreed.
                      final wide = box.maxWidth >= 800;
                      return Row(
                        children: [
                          SizedBox(width: wide ? 184 : 66, child: _tools(wide)),
                          Expanded(child: DrawingCanvas(controller: c)),
                          if (wide) SizedBox(width: 224, child: _layers()),
                        ],
                      );
                    },
                  ),
                ),
                _palette(),
                _status(),
              ],
            ),
          ),
        ),
      ),
    ),
  );
  Widget _menuBar() => Container(
    width: double.infinity,
    alignment: Alignment.centerLeft,
    color: const Color(0xff202020),
    child: SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      child: Row(
        children: [
          PopupMenuButton<String>(
            tooltip: 'Archivo',
            child: const Padding(
              padding: EdgeInsets.all(14),
              child: Text('Archivo'),
            ),
            onSelected: (v) => run(
              () => switch (v) {
                'new' => create(),
                'open' => open(),
                'save' => save(),
                _ => save(png: true),
              },
            ),
            itemBuilder: (_) => const [
              PopupMenuItem(value: 'new', child: Text('Crear ilustración')),
              PopupMenuItem(
                value: 'open',
                child: Text('Abrir imagen o proyecto'),
              ),
              PopupMenuItem(value: 'save', child: Text('Guardar proyecto')),
              PopupMenuItem(value: 'png', child: Text('Exportar PNG')),
            ],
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
          TextButton(
            onPressed: () => showModalBottomSheet<void>(
              context: context,
              builder: (_) => SizedBox(height: 420, child: _layers()),
            ),
            child: const Text('Capas'),
          ),
          TextButton(onPressed: help, child: const Text('Ayuda')),
          const SizedBox(width: 16),
          Text(
            '${c.title}${c.dirty ? ' • Sin guardar' : ''} — Velyntora Drawing',
          ),
          const SizedBox(width: 20),
          IconButton(
            tooltip: 'Guardar proyecto',
            onPressed: busy ? null : () => run(save),
            icon: const Icon(Icons.save_alt),
          ),
        ],
      ),
    ),
  );
  Widget _options() => Container(
    width: double.infinity,
    alignment: Alignment.centerLeft,
    color: const Color(0xff303030),
    padding: const EdgeInsets.symmetric(horizontal: 10),
    child: SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      child: Row(
        children: [
          Text(c.tool),
          const SizedBox(width: 16),
          if ([
            'Pincel',
            'Lápiz',
            'Borrador',
            'Línea',
            'Rectángulo',
            'Elipse',
          ].contains(c.tool)) ...[
            Text('Tamaño: ${c.size.round()} px'),
            SizedBox(
              width: 180,
              child: Slider(
                min: 1,
                max: 300,
                value: c.size,
                onChanged: (n) => c.settings(width: n),
              ),
            ),
          ],
          const Text('Opacidad'),
          SizedBox(
            width: 150,
            child: Slider(
              value: c.opacity,
              onChanged: (n) => c.settings(alpha: n),
            ),
          ),
          Text('${(c.opacity * 100).round()} %'),
          if (c.tool == 'Cubeta') ...[
            const SizedBox(width: 16),
            const Text('Tolerancia'),
            SizedBox(
              width: 180,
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
  Widget _tools(bool wide) => Material(
    color: const Color(0xff252525),
    child: ListView(
      children: [
        const Padding(
          padding: EdgeInsets.all(10),
          child: Text('Herramientas', maxLines: 1, overflow: TextOverflow.clip),
        ),
        for (final t in tools)
          Tooltip(
            message: t.$1,
            child: ListTile(
              dense: true,
              selected: c.tool == t.$1,
              selectedTileColor: const Color(0xff46554e),
              leading: Icon(t.$2, size: 21),
              title: wide
                  ? Text(
                      t.$1,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(fontSize: 12),
                    )
                  : null,
              onTap: () => c.settings(selected: t.$1),
            ),
          ),
      ],
    ),
  );
  Widget _layers() => Material(
    color: const Color(0xff252525),
    child: Column(
      children: [
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12),
          child: Row(
            children: [
              const Expanded(child: Text('Capas')),
              IconButton(
                tooltip: 'Añadir capa',
                onPressed: () => run(() => c.layer('add', c.active)),
                icon: const Icon(Icons.add),
              ),
            ],
          ),
        ),
        Expanded(
          child: ListView(
            children: [
              for (int i = c.layers.length - 1; i >= 0; i--)
                ListTile(
                  dense: true,
                  selected: i == c.active,
                  selectedTileColor: const Color(0xff46554e),
                  leading: IconButton(
                    tooltip: 'Visibilidad',
                    icon: Icon(
                      c.layers[i]['visible'] == true
                          ? Icons.visibility
                          : Icons.visibility_off,
                      size: 18,
                    ),
                    onPressed: () => run(
                      () =>
                          c.layer('visible', i, c.layers[i]['visible'] != true),
                    ),
                  ),
                  title: Text(
                    c.layers[i]['name'] as String,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                  onTap: () => run(
                    () => c.command('layer', {'action': 'select', 'index': i}),
                  ),
                ),
            ],
          ),
        ),
        if (c.layers.isNotEmpty) ...[
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12),
            child: DropdownButton<int>(
              isExpanded: true,
              value: c.layers[c.active]['mode'] as int,
              items: [
                for (var i = 0; i < blendNames.length; i++)
                  DropdownMenuItem(
                    value: i,
                    child: Text(blendNames[i], overflow: TextOverflow.ellipsis),
                  ),
              ],
              onChanged: (value) {
                if (value != null) run(() => c.layer('mode', c.active, value));
              },
            ),
          ),
          const Text('Opacidad de capa'),
          Slider(
            value: (c.layers[c.active]['opacity'] as num).toDouble(),
            onChanged: (v) => run(() => c.layer('opacity', c.active, v)),
          ),
          Wrap(
            children: [
              IconButton(
                tooltip: 'Duplicar',
                onPressed: () => run(() => c.layer('duplicate', c.active)),
                icon: const Icon(Icons.copy),
              ),
              IconButton(
                tooltip: 'Subir',
                onPressed: c.active + 1 < c.layers.length
                    ? () => run(() => c.layer('up', c.active))
                    : null,
                icon: const Icon(Icons.arrow_upward),
              ),
              IconButton(
                tooltip: 'Bajar',
                onPressed: c.active > 0
                    ? () => run(() => c.layer('down', c.active))
                    : null,
                icon: const Icon(Icons.arrow_downward),
              ),
              IconButton(
                tooltip: 'Eliminar capa',
                onPressed: c.layers.length > 1
                    ? () => run(() => c.layer('remove', c.active))
                    : null,
                icon: const Icon(Icons.delete_outline),
              ),
            ],
          ),
        ],
      ],
    ),
  );
  Widget _palette() => Container(
    color: const Color(0xff202020),
    height: 44,
    child: ListView(
      scrollDirection: Axis.horizontal,
      children: [
        IconButton(
          tooltip: 'Elegir color HEX',
          onPressed: colorDialog,
          icon: Icon(Icons.palette, color: c.color),
        ),
        for (final color in palette)
          Padding(
            padding: const EdgeInsets.all(5),
            child: InkWell(
              onTap: () => c.settings(ink: color),
              child: Container(
                width: 28,
                decoration: BoxDecoration(
                  color: color,
                  border: Border.all(
                    color: c.color == color ? Colors.white : Colors.grey,
                    width: c.color == color ? 2 : 1,
                  ),
                ),
              ),
            ),
          ),
      ],
    ),
  );
  Widget _status() => Container(
    color: const Color(0xff202020),
    padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 5),
    child: Row(
      children: [
        Text('${c.width} × ${c.height} px'),
        const SizedBox(width: 18),
        Text('${c.layers.length} capas'),
        const Spacer(),
        const Flexible(
          child: Text(
            'Velyntora Drawing · Prueba de migración',
            overflow: TextOverflow.ellipsis,
          ),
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
