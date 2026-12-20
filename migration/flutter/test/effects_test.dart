import 'dart:isolate';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:velyntora_drawing/editor/effects_dialog.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  test(
    'all 32 effect dialog defaults execute through Rust FFI and undo',
    () async {
      expect(advancedEffects.length, 32);
      final engine = await EngineWorker.start();
      addTearDown(engine.close);
      for (final spec in advancedEffects) {
        final created = await engine.command({
          'op': 'new',
          'width': 8,
          'height': 8,
        });
        final h = created['handle'] as int;
        final before = await engine.bytes('save', {'handle': h});
        await engine.command({
          'op': 'advanced_effect',
          'handle': h,
          ...spec.defaults(0x80ff0000),
        });
        await engine.command({'op': 'undo', 'handle': h});
        final after = await engine.bytes('save', {'handle': h});
        expect(after, before, reason: spec.name);
        await engine.command({'op': 'close', 'handle': h});
      }
      final ppm = Uint8List.fromList('P3\n2 1\n255\n255 0 0 0 255 0'.codeUnits);
      final imported = await engine.request('loadImage', {
        'bytes': TransferableTypedData.fromList([ppm]),
      }) as int;
      for (final kind in [9, 10]) {
        final encoded = await engine.bytes('export', {
          'handle': imported,
          'kind': kind,
        });
        final restored = await engine.request('loadImage', {
          'bytes': TransferableTypedData.fromList([encoded]),
        }) as int;
        final a = await engine.bytes('render', {
          'handle': imported,
          'width': 2,
          'height': 1,
        });
        final b = await engine.bytes('render', {
          'handle': restored,
          'width': 2,
          'height': 1,
        });
        expect(a, b);
        await engine.command({'op': 'close', 'handle': restored});
      }
    },
  );
  for (final width in [380.0, 1200.0]) {
    testWidgets(
      'all effect dialogs fit at width $width and preserve integer controls',
      (tester) async {
        tester.view.physicalSize = Size(width, 900);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.resetPhysicalSize);
        addTearDown(tester.view.resetDevicePixelRatio);
        for (final spec in advancedEffects) {
          Map<String, dynamic>? result;
          await tester.pumpWidget(
            MaterialApp(
              home: Builder(
                builder: (context) => Scaffold(
                  body: TextButton(
                    onPressed: () async {
                      result = await showDialog<Map<String, dynamic>>(
                        context: context,
                        builder: (_) =>
                            EffectDialog(spec: spec, color: 0x80ff0000),
                      );
                    },
                    child: const Text('Abrir'),
                  ),
                ),
              ),
            ),
          );
          await tester.tap(find.text('Abrir'));
          await tester.pumpAndSettle();
          expect(find.text(spec.name), findsOneWidget);
          if (spec.fields.isNotEmpty) {
            final field = spec.fields.first;
            final slider = tester.widget<Slider>(
              find.byKey(Key('effect-${field.$1}')),
            );
            slider.onChanged!(field.$3.toDouble());
            await tester.pump();
          }
          await tester.tap(find.text('Aplicar'));
          await tester.pumpAndSettle();
          expect(result!['family'], spec.family);
          expect(result!['kind'], spec.kind);
          for (final field in spec.fields) {
            expect(result![field.$1], isA<int>());
          }
          expect(tester.takeException(), isNull, reason: spec.name);
          await tester.tap(find.text('Abrir'));
          await tester.pumpAndSettle();
          await tester.tap(find.text('Cancelar'));
          await tester.pumpAndSettle();
          expect(result, isNull);
        }
      },
    );
  }
}
