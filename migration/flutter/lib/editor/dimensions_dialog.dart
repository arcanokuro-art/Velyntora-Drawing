import 'package:material_ui/material_ui.dart';

class DimensionsDialog extends StatefulWidget {
  const DimensionsDialog({
    super.key,
    required this.width,
    required this.height,
    required this.canvas,
  });
  final int width, height;
  final bool canvas;
  @override
  State<DimensionsDialog> createState() => _DimensionsDialogState();
}

class _DimensionsDialogState extends State<DimensionsDialog> {
  late final w = TextEditingController(text: widget.width.toString());
  late final h = TextEditingController(text: widget.height.toString());
  bool percent = false, locked = true;
  int anchor = 4;
  String method = 'bilinear';
  String? error;
  @override
  void dispose() {
    w.dispose();
    h.dispose();
    super.dispose();
  }

  double? value(String s) {
    final n = double.tryParse(s.replaceAll(',', '.'));
    return n != null && n.isFinite && n > 0 ? n : null;
  }

  void sync(bool width, String input) {
    if (!locked) return;
    final n = value(input);
    if (n == null) return;
    final other = percent
        ? n
        : width
        ? n * widget.height / widget.width
        : n * widget.width / widget.height;
    final controller = width ? h : w;
    controller.text = percent
        ? other.toStringAsFixed(2)
        : other.round().toString();
  }

  void unit(bool next) {
    if (next == percent) return;
    final ww = value(w.text), hh = value(h.text);
    setState(() {
      if (ww != null) {
        w.text = next
            ? (ww / widget.width * 100).toStringAsFixed(2)
            : (ww * widget.width / 100).round().toString();
      }
      if (hh != null) {
        h.text = next
            ? (hh / widget.height * 100).toStringAsFixed(2)
            : (hh * widget.height / 100).round().toString();
      }
      percent = next;
    });
  }

  void apply() {
    final ww = value(w.text), hh = value(h.text);
    if (ww == null || hh == null) {
      setState(() => error = 'Introduce medidas válidas.');
      return;
    }
    final width = (percent ? ww * widget.width / 100 : ww).round(),
        height = (percent ? hh * widget.height / 100 : hh).round();
    if (width < 1 || height < 1 || width > 6000 || height > 6000) {
      setState(() => error = 'Cada lado debe medir entre 1 y 6000 píxeles.');
      return;
    }
    Navigator.pop(context, <String, dynamic>{
      'width': width,
      'height': height,
      if (widget.canvas) 'anchor': anchor,
      if (!widget.canvas) 'method': method,
    });
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: Text(widget.canvas ? 'Tamaño del lienzo' : 'Tamaño de imagen'),
    content: SizedBox(
      width: 400,
      child: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            DropdownButton<bool>(
              value: percent,
              isExpanded: true,
              items: const [
                DropdownMenuItem(value: false, child: Text('Píxeles')),
                DropdownMenuItem(value: true, child: Text('Porcentaje')),
              ],
              onChanged: (n) {
                if (n != null) unit(n);
              },
            ),
            TextField(
              key: const Key('dimension-width'),
              controller: w,
              keyboardType: const TextInputType.numberWithOptions(
                decimal: true,
              ),
              decoration: const InputDecoration(labelText: 'Anchura'),
              onChanged: (n) => sync(true, n),
            ),
            TextField(
              key: const Key('dimension-height'),
              controller: h,
              keyboardType: const TextInputType.numberWithOptions(
                decimal: true,
              ),
              decoration: const InputDecoration(labelText: 'Altura'),
              onChanged: (n) => sync(false, n),
            ),
            CheckboxListTile(
              contentPadding: EdgeInsets.zero,
              title: const Text('Conservar proporción'),
              value: locked,
              onChanged: (v) => setState(() => locked = v ?? true),
            ),
            if (widget.canvas) ...[
              const Text('Anclaje del contenido'),
              Wrap(
                spacing: 4,
                children: [
                  for (var i = 0; i < 9; i++)
                    ChoiceChip(
                      label: Text(
                        const ['↖', '↑', '↗', '←', '•', '→', '↙', '↓', '↘'][i],
                      ),
                      selected: anchor == i,
                      onSelected: (_) => setState(() => anchor = i),
                    ),
                ],
              ),
              const Text(
                'El contenido conserva su tamaño. El área nueva es transparente; lo que queda fuera se recorta.',
              ),
            ] else ...[
              DropdownButton<String>(
                value: method,
                isExpanded: true,
                items: const [
                  DropdownMenuItem(
                    value: 'nearest',
                    child: Text('Vecino más cercano'),
                  ),
                  DropdownMenuItem(
                    value: 'bilinear',
                    child: Text('Bilineal (alfa premultiplicado)'),
                  ),
                ],
                onChanged: (n) {
                  if (n != null) setState(() => method = n);
                },
              ),
              const Text(
                'Redimensiona todas las capas y rasteriza los objetos de texto e imagen. Puedes deshacer para recuperar sus fuentes.',
              ),
            ],
            if (error != null)
              Text(error!, style: const TextStyle(color: Colors.red)),
          ],
        ),
      ),
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.pop(context),
        child: const Text('Cancelar'),
      ),
      FilledButton(onPressed: apply, child: const Text('Aplicar')),
    ],
  );
}
