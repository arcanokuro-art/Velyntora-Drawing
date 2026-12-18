import 'studio_theme.dart';

import 'package:material_ui/material_ui.dart';

import 'controller.dart';
import 'recent_store.dart';
import 'document_actions.dart';

/// Original shared desktop/tablet structure and artwork; phone redesign is deferred.
class DrawingHome extends StatefulWidget {
  const DrawingHome({
    super.key,
    required this.controller,
    required this.onOpened,
    this.hasDocument = false,
  });
  final EditorController controller;
  final VoidCallback onOpened;
  final bool hasDocument;
  @override
  State<DrawingHome> createState() => _DrawingHomeState();
}

class _DrawingHomeState extends State<DrawingHome> {
  bool busy = false;
  Future<void> run(Future<bool> Function() action) async {
    if (busy) return;
    setState(() => busy = true);
    try {
      if (await action() && mounted) widget.onOpened();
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
    if (!widget.controller.dirty && !widget.controller.hasCurve) return true;
    return await showDialog<bool>(
          context: context,
          builder: (context) => AlertDialog(
            title: const Text('Hay cambios sin guardar'),
            content: const Text(
              'Puedes volver al dibujo para guardarlo antes de abrir o crear otro.',
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.pop(context, false),
                child: const Text('Volver'),
              ),
              FilledButton(
                onPressed: () => Navigator.pop(context, true),
                child: const Text('Continuar sin guardar'),
              ),
            ],
          ),
        ) ??
        false;
  }

  Widget action(
    String title,
    Future<bool> Function() callback, {
    bool primary = false,
  }) => Padding(
    padding: const EdgeInsets.only(top: 12),
    child: SizedBox(
      width: double.infinity,
      height: 54,
      child: primary
          ? FilledButton(
              onPressed: busy ? null : () => run(callback),
              child: Text(title),
            )
          : OutlinedButton(
              onPressed: busy ? null : () => run(callback),
              child: Text(title),
            ),
    ),
  );
  Widget get logo => Image.asset(
    'assets/velyntora_logo.webp',
    height: 56,
    color: StudioTheme.primary,
    colorBlendMode: BlendMode.srcIn,
    semanticLabel: 'Velyntora',
  );
  void help() {
    showDialog<void>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Cómo empezar'),
        content: const SingleChildScrollView(
          child: Text(
            'Crea una ilustración y elige sus dimensiones, o abre una imagen de tu dispositivo.\n\nEl editor coloca las herramientas a la izquierda, el lienzo al centro y las capas a la derecha en pantallas grandes. En ventanas estrechas puedes abrir esos paneles con sus botones.\n\nGuarda tus dibujos en .vlycore para conservar capas y objetos editables. ORA intercambia capas rasterizadas con otros programas. Exportar una imagen crea una copia del resultado.\n\nArchivo → Volver a Inicio conserva el documento en memoria. Continuar dibujo permite volver al editor. Abrir o crear otro documento pide confirmación cuando hay cambios pendientes.\n\nAyuda dentro del editor describe los pinceles, selecciones, texto, curvas y atajos. Esta compilación es una prueba de migración.',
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
  }

  Widget controls() => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      const Text(
        'DIBUJO',
        textAlign: TextAlign.center,
        style: TextStyle(fontSize: 30, fontWeight: FontWeight.bold),
      ),
      const SizedBox(height: 12),
      const Text(
        'Empieza con un lienzo en blanco\no edita una imagen de tu dispositivo.',
        textAlign: TextAlign.center,
      ),
      action(
        'Crear ilustración',
        () => chooseNewDocument(context, widget.controller, discard: discard),
        primary: true,
      ),
      action(
        'Abrir imagen',
        () => chooseOpenDocument(context, widget.controller, discard: discard),
      ),
    ],
  );
  Widget recentProjects() => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      const SizedBox(height: 20),
      const Text(
        'Copias de proyectos recientes',
        style: TextStyle(fontWeight: FontWeight.bold),
      ),
      const Text(
        'Copias locales de proyectos abiertos o guardados de hasta 64 MiB. Máximo ocho y 128 MiB en disco. Quitar una copia no elimina el archivo original.',
      ),
      if (widget.controller.recents?.entries.isEmpty ?? true)
        const Padding(
          padding: EdgeInsets.all(12),
          child: Text('Todavía no hay copias recientes.'),
        ),
      for (final entry
          in widget.controller.recents?.entries ?? <RecentProject>[])
        ListTile(
          contentPadding: EdgeInsets.zero,
          title: Text(
            entry.title,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
          subtitle: Text(
            DateTime.fromMillisecondsSinceEpoch(entry.created)
                .toLocal()
                .toString()
                .split('.')
                .first,
          ),
          onTap: busy
              ? null
              : () => run(() async {
                  if (!await discard()) return false;
                  await widget.controller.openRecent(entry);
                  return true;
                }),
          trailing: IconButton(
            tooltip: 'Quitar copia reciente',
            onPressed: busy
                ? null
                : () => run(() async {
                    await widget.controller.recents!.remove(entry);
                    return false;
                  }),
            icon: const Icon(Icons.close),
          ),
        ),
      if (widget.controller.recentError != null)
        const Text('No se pudo actualizar la lista de copias recientes.'),
    ],
  );

  Widget projects() => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      logo,
      const SizedBox(height: 16),
      const Text(
        'Drawing',
        textAlign: TextAlign.center,
        style: TextStyle(fontSize: 26, fontWeight: FontWeight.bold),
      ),
      const SizedBox(height: 8),
      const Text('Prueba de migración', textAlign: TextAlign.center),
      const SizedBox(height: 28),
      if (widget.hasDocument)
        action('Continuar dibujo', () async => true, primary: true),
      action(
        'Abrir proyecto',
        () => chooseOpenDocument(
          context,
          widget.controller,
          discard: discard,
          projectOnly: true,
        ),
      ),
      Padding(
        padding: const EdgeInsets.only(top: 12),
        child: OutlinedButton(
          onPressed: help,
          child: const Padding(
            padding: EdgeInsets.all(16),
            child: Text('Cómo empezar'),
          ),
        ),
      ),
      recentProjects(),
      if (busy)
        const Padding(
          padding: EdgeInsets.all(16),
          child: LinearProgressIndicator(),
        ),
      const Padding(
        padding: EdgeInsets.only(top: 24),
        child: Text('Velyntora Drawing · Zaskar', textAlign: TextAlign.center),
      ),
    ],
  );
  @override
  Widget build(BuildContext context) => Scaffold(
    backgroundColor: StudioTheme.background,
    body: SafeArea(
      child: LayoutBuilder(
        builder: (context, box) {
          if (box.maxWidth >= 700 &&
              (box.maxHeight >= 600 || box.maxWidth >= 1000)) {
            return Row(
              children: [
                Expanded(
                  flex: 36,
                  child: Stack(
                    fit: StackFit.expand,
                    children: [
                      Image.asset(
                        'assets/start_drawing.webp',
                        fit: BoxFit.cover,
                        excludeFromSemantics: true,
                      ),
                      const ColoredBox(color: Color(0xeeF6F4FA)),
                      Center(
                        child: SingleChildScrollView(
                          padding: const EdgeInsets.all(24),
                          child: controls(),
                        ),
                      ),
                    ],
                  ),
                ),
                Expanded(
                  flex: 64,
                  child: Center(
                    child: SingleChildScrollView(
                      padding: const EdgeInsets.all(32),
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(maxWidth: 600),
                        child: projects(),
                      ),
                    ),
                  ),
                ),
              ],
            );
          }
          return SingleChildScrollView(
            padding: const EdgeInsets.all(24),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                logo,
                const SizedBox(height: 24),
                controls(),
                const SizedBox(height: 12),
                if (widget.hasDocument)
                  action('Continuar dibujo', () async => true),
                action(
                  'Abrir proyecto',
                  () => chooseOpenDocument(
                    context,
                    widget.controller,
                    discard: discard,
                    projectOnly: true,
                  ),
                ),
                TextButton(onPressed: help, child: const Text('Cómo empezar')),
                recentProjects(),
                const SizedBox(height: 16),
                ClipRRect(
                  borderRadius: BorderRadius.circular(16),
                  child: Image.asset(
                    'assets/start_drawing.webp',
                    height: 150,
                    fit: BoxFit.cover,
                    excludeFromSemantics: true,
                  ),
                ),
                const SizedBox(height: 16),
                const Text(
                  'Prueba de migración · Velyntora Drawing',
                  textAlign: TextAlign.center,
                ),
                if (busy) const LinearProgressIndicator(),
              ],
            ),
          );
        },
      ),
    ),
  );
}
