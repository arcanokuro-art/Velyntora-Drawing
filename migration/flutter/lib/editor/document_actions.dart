import 'package:file_picker/file_picker.dart';
import 'package:material_ui/material_ui.dart';

import 'controller.dart';

Future<bool> chooseNewDocument(
  BuildContext context,
  EditorController c, {
  Future<bool> Function()? discard,
}) async {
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
  if (result == true &&
      context.mounted &&
      (discard == null || await discard())) {
    try {
      await c.create(int.tryParse(w.text) ?? 0, int.tryParse(h.text) ?? 0);
      return true;
    } finally {
      w.dispose();
      h.dispose();
    }
  }
  w.dispose();
  h.dispose();
  return false;
}

Future<bool> chooseOpenDocument(
  BuildContext context,
  EditorController c, {
  Future<bool> Function()? discard,
  bool projectOnly = false,
}) async {
  final file = await FilePicker.pickFile();
  if (file == null || !context.mounted) return false;
  if (discard != null && !await discard()) return false;
  if (projectOnly &&
      !file.name.toLowerCase().endsWith('.vlycore') &&
      !file.name.toLowerCase().endsWith('.ora')) {
    throw StateError('Elige un proyecto .vlycore o .ora');
  }
  final bytes = await file.readAsBytes();
  if (file.name.toLowerCase().endsWith('.vlycore') ||
      file.name.toLowerCase().endsWith('.ora')) {
    await c.open(bytes, file.name);
  } else {
    await c.importImage(bytes, file.name);
  }
  return true;
}
