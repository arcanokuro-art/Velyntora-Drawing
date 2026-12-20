import 'package:material_ui/material_ui.dart';

typedef EffectField = (String, String, int, int, int);

class EffectSpec {
  const EffectSpec(this.family, this.kind, this.name);
  final String family, name;
  final int kind;
  List<EffectField> get fields {
    final k = kind;
    switch (family) {
      case 'blur':
        return [
          (
            'amount',
            k == 0
                ? 'Radio (px)'
                : k == 1
                ? 'Distancia (px)'
                : k == 2
                ? 'Ángulo del arco (°)'
                : 'Intensidad (%)',
            0,
            k == 0
                ? 32
                : k == 2
                ? 45
                : 100,
            k == 0 ? 3 : 10,
          ),
          if (k == 1) ('angle', 'Dirección (°)', -180, 180, 0),
          if (k >= 2) ...[
            ('cx', 'Centro horizontal (%)', 0, 100, 50),
            ('cy', 'Centro vertical (%)', 0, 100, 50),
          ],
        ];
      case 'distortion':
        return [
          (
            'amount',
            k == 0 ? 'Giro (°)' : 'Intensidad',
            k == 0
                ? -180
                : k == 4
                ? 0
                : -100,
            k == 0 ? 180 : 100,
            40,
          ),
          if (k != 4)
            ('size', k <= 1 ? 'Radio (%)' : 'Periodo (px)', 1, 100, 50),
          if (k == 3) ('angle', 'Dirección (°)', -180, 180, 0),
          if (k < 4) ...[
            ('cx', 'Centro horizontal (%)', 0, 100, 50),
            ('cy', 'Centro vertical (%)', 0, 100, 50),
          ],
        ];
      case 'artistic':
        return [
          (
            'strength',
            k == 0
                ? 'Niveles de intensidad'
                : k == 5
                ? 'Percentil (%)'
                : 'Intensidad (%)',
            k == 0 ? 2 : 0,
            k == 0 ? 32 : 100,
            k == 0
                ? 8
                : k == 5
                ? 50
                : 100,
          ),
          if (k != 2 && k != 6)
            (
              'radius',
              'Radio (px)',
              1,
              k == 0
                  ? 8
                  : k == 5
                  ? 4
                  : 16,
              2,
            ),
          if (k == 2 || k == 6)
            (
              'threshold',
              k == 2 ? 'Umbral de contorno' : 'Rojo mínimo',
              0,
              255,
              80,
            ),
        ];
      case 'render':
        return [
          (
            'scale',
            k < 3 ? 'Escala (px)' : 'Zoom',
            1,
            k < 3 ? 512 : 100,
            k < 3 ? 64 : 1,
          ),
          if (k == 0 || k >= 3)
            (
              'detail',
              k == 0 ? 'Octavas' : 'Iteraciones',
              1,
              k == 0 ? 8 : 128,
              k == 0 ? 5 : 48,
            ),
          if (k != 3) ('seed', 'Semilla', 0, 10000, 0),
        ];
      case 'object':
        return [
          if (k != 0) ('amount', 'Radio (px)', 0, 64, 6),
          ('tolerance', 'Tolerancia alfa', 0, 255, 20),
        ];
      default:
        return [
          (
            'amount',
            k == 0
                ? 'Distancia (px)'
                : k == 1
                ? 'Radio (px)'
                : 'Intensidad (%)',
            0,
            k == 0
                ? 64
                : k == 1
                ? 32
                : 100,
            k <= 1 ? 4 : 100,
          ),
          if (k != 1)
            (
              'size',
              k == 0
                  ? 'Fragmentos'
                  : k == 2
                  ? 'Escala (px)'
                  : k == 3
                  ? 'Radio (%)'
                  : k == 7
                  ? 'Niveles por canal'
                  : 'Radio (px)',
              k == 0 || k == 7 ? 2 : 1,
              k == 0 || k == 7
                  ? 16
                  : k == 2
                  ? 128
                  : k == 3
                  ? 100
                  : k == 4
                  ? 3
                  : 8,
              k == 0
                  ? 4
                  : k == 2
                  ? 32
                  : k == 3
                  ? 100
                  : k == 7
                  ? 4
                  : 2,
            ),
          if (k == 0 || k == 6) ('parameter', 'Dirección (°)', -180, 180, 0),
          if (k == 2) ('parameter', 'Semilla', 0, 10000, 0),
          if (k == 4) ('parameter', 'Tolerancia RGB', 0, 255, 60),
        ];
    }
  }

  Map<String, dynamic> defaults(int color) => {
    'family': family,
    'kind': kind,
    for (final f in fields) f.$1: f.$5,
    if (family == 'object') ...{
      'color': color,
      'option': kind == 2,
      if (kind == 0) 'amount': 4,
    },
    if (family == 'render') ...{'first': color, 'second': 0xffffffff},
  };
}

const effectFamilies = <String, String>{
  'blur': 'Desenfoques',
  'distortion': 'Distorsiones',
  'artistic': 'Estilos y fotografía',
  'render': 'Generar patrones',
  'object': 'Objetos y bordes',
  'utility': 'Filtros adicionales',
};
final advancedEffects = <EffectSpec>[
  for (final (i, n) in ['Gaussiano', 'Movimiento', 'Radial', 'Zoom'].indexed)
    EffectSpec('blur', i, n),
  for (final (i, n) in [
    'Remolino',
    'Abombar / pellizcar',
    'Ondas radiales',
    'Cristales',
    'Escarcha',
  ].indexed)
    EffectSpec('distortion', i, n),
  for (final (i, n) in [
    'Pintura al óleo',
    'Boceto a lápiz',
    'Boceto a tinta',
    'Resplandor',
    'Retrato suave',
    'Mediana / percentil',
    'Reducir ojos rojos',
  ].indexed)
    EffectSpec('artistic', i, n),
  for (final (i, n) in [
    'Nubes',
    'Voronoi',
    'Celdas',
    'Mandelbrot',
    'Julia',
  ].indexed)
    EffectSpec('render', i, n),
  for (final (i, n) in [
    'Alinear objeto',
    'Suavizar borde alfa',
    'Contorno de objeto',
  ].indexed)
    EffectSpec('object', i, n),
  for (final (i, n) in [
    'Fragmentar',
    'Desenfoque de lente',
    'Abolladuras',
    'Inversión polar',
    'Reducir ruido',
    'Contorno de bordes',
    'Relieve direccional',
    'Tramado ordenado',
  ].indexed)
    EffectSpec('utility', i, n),
];
Future<EffectSpec?> chooseEffect(BuildContext context, String family) =>
    showDialog<EffectSpec>(
      context: context,
      builder: (context) => SimpleDialog(
        title: Text(effectFamilies[family]!),
        children: [
          for (final spec in advancedEffects.where((s) => s.family == family))
            SimpleDialogOption(
              onPressed: () => Navigator.pop(context, spec),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 10),
                child: Text(spec.name),
              ),
            ),
          SimpleDialogOption(
            onPressed: () => Navigator.pop(context),
            child: const Text('Cancelar'),
          ),
        ],
      ),
    );

class EffectDialog extends StatefulWidget {
  const EffectDialog({super.key, required this.spec, required this.color});
  final EffectSpec spec;
  final int color;
  @override
  State<EffectDialog> createState() => _EffectDialogState();
}

class _EffectDialogState extends State<EffectDialog> {
  late final Map<String, dynamic> values = widget.spec.defaults(widget.color);
  @override
  Widget build(BuildContext context) {
    final spec = widget.spec;
    const positions = [
      'Arriba izquierda',
      'Arriba centro',
      'Arriba derecha',
      'Centro izquierda',
      'Centro',
      'Centro derecha',
      'Abajo izquierda',
      'Abajo centro',
      'Abajo derecha',
    ];
    return AlertDialog(
      title: Text(spec.name),
      content: SizedBox(
        width: 420,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (spec.family == 'render')
                const Text(
                  'Reemplaza los píxeles de la capa o selección. Usa el color de dibujo como primer color. Máximo 4 millones de píxeles.',
                ),
              if (spec.family == 'object')
                const Text(
                  'Detecta el objeto por su alfa. La alineación usa el lienzo o los límites de la selección. El contorno usa el color de dibujo actual.',
                ),
              if (spec.family == 'artistic' && spec.kind == 6)
                const Text(
                  'Selecciona el área de los ojos para limitar la corrección.',
                ),
              if (spec.family == 'object' && spec.kind == 0)
                DropdownButton<int>(
                  value: values['amount'] as int,
                  isExpanded: true,
                  items: [
                    for (var i = 0; i < 9; i++)
                      DropdownMenuItem(value: i, child: Text(positions[i])),
                  ],
                  onChanged: (n) {
                    if (n != null) {
                      setState(() => values['amount'] = n);
                    }
                  },
                ),
              for (final f in spec.fields) ...[
                Text('${f.$2}: ${values[f.$1]}'),
                Slider(
                  key: Key('effect-${f.$1}'),
                  min: f.$3.toDouble(),
                  max: f.$4.toDouble(),
                  divisions: f.$4 - f.$3,
                  value: (values[f.$1] as int).toDouble(),
                  onChanged: (n) => setState(() => values[f.$1] = n.round()),
                ),
              ],
              if (spec.family == 'object' && spec.kind != 0)
                CheckboxListTile(
                  contentPadding: EdgeInsets.zero,
                  title: Text(
                    spec.kind == 1
                        ? 'Suavizar también el borde del lienzo'
                        : 'Contorno con alfa gradual',
                  ),
                  value: values['option'] as bool,
                  onChanged: (v) =>
                      setState(() => values['option'] = v ?? false),
                ),
              if (spec.family == 'render')
                DropdownButton<int>(
                  value: values['second'] as int,
                  isExpanded: true,
                  items: const [
                    DropdownMenuItem(
                      value: 0xffffffff,
                      child: Text('Segundo color: blanco'),
                    ),
                    DropdownMenuItem(
                      value: 0xff000000,
                      child: Text('Segundo color: negro'),
                    ),
                    DropdownMenuItem(
                      value: 0,
                      child: Text('Segundo color: transparente'),
                    ),
                  ],
                  onChanged: (v) {
                    if (v != null) {
                      setState(() => values['second'] = v);
                    }
                  },
                ),
              const Text(
                'Se aplica a la capa activa y respeta la selección. Aplicar confirma un único cambio que puedes deshacer. Cancelar conserva el documento.',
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
          onPressed: () => Navigator.pop(context, values),
          child: const Text('Aplicar'),
        ),
      ],
    );
  }
}
