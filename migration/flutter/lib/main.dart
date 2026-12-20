import 'editor/studio_theme.dart';

import 'dart:io';
import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'editor/controller.dart';
import 'editor/home.dart';
import 'editor/workspace.dart';
import 'editor/background_model.dart';
import 'engine/worker.dart';

Future<void> main(List<String> arguments) async {
  WidgetsFlutterBinding.ensureInitialized();
  LicenseRegistry.addLicense(() async* {
    for (final entry in {
      'MI-GAN': 'MI-GAN-LICENSE.txt',
      'BiRefNet': 'BiRefNet-LICENSE.txt',
      'ONNX Runtime': 'ONNX-Runtime-LICENSE.txt',
    }.entries) {
      yield LicenseEntryWithLineBreaks([
        entry.key,
      ], await rootBundle.loadString('assets/remove_ai/${entry.value}'));
    }
  });
  if (arguments.contains('--smoke-test')) {
    EngineWorker? engine;
    try {
      engine = await EngineWorker.start();
      final created = await engine.command({
        'op': 'new',
        'width': 32,
        'height': 32,
      });
      final handle = created['handle'] as int;
      await engine.command({'op': 'begin', 'handle': handle});
      await engine.command({
        'op': 'stroke',
        'handle': handle,
        'x0': 2,
        'y0': 16,
        'x1': 30,
        'y1': 16,
        'size': 4,
        'color': 0xff0080ff,
      });
      await engine.command({'op': 'end', 'handle': handle});
      final pixels = await engine.bytes('render', {
        'handle': handle,
        'width': 32,
        'height': 32,
      });
      final i = (16 * 32 + 16) * 4;
      if (pixels[i] != 0 ||
          pixels[i + 1] != 128 ||
          pixels[i + 2] != 255 ||
          pixels[i + 3] != 255) {
        throw StateError('El paquete no dibuja correctamente');
      }
      final folder = File(Platform.resolvedExecutable).parent.path;
      final task = await engine.command({
        'op': 'ai_start',
        'handle': handle,
        'model':
            '$folder/data/flutter_assets/assets/remove_ai/migan_pipeline_v2.onnx',
        'runtime': '$folder/lib/libonnxruntime.so',
        'strokes': [
          {
            'size': 4,
            'points': [
              [15, 16],
              [18, 16],
            ],
          },
        ],
      });
      final deadline = DateTime.now().add(const Duration(seconds: 30));
      while (true) {
        final status = await engine.command({
          'op': 'ai_status',
          'handle': handle,
          'job': task['job'],
        });
        if (status['done'] == true) {
          if (status['error'] != null || status['ready'] != true) {
            throw StateError('IA empaquetada: $status');
          }
          break;
        }
        if (DateTime.now().isAfter(deadline)) {
          throw StateError('La IA empaquetada no respondió');
        }
        await Future<void>.delayed(const Duration(milliseconds: 50));
      }
      await engine.bytes('aiPreview', {
        'handle': handle,
        'width': 32,
        'height': 32,
      });
      await engine.command({
        'op': 'ai_apply',
        'handle': handle,
        'job': task['job'],
      });
      await engine.command({'op': 'undo', 'handle': handle});
      final model=await BackgroundModel.install(engine,handle:handle);
      final bg=await engine.command({'op':'ai_start','handle':handle,'task':'background','model':model,'runtime':'$folder/lib/libonnxruntime.so'});
      final bgDeadline=DateTime.now().add(const Duration(seconds:150));
      while(true) {
        final status=await engine.command({'op':'ai_status','handle':handle,'job':bg['job']});
        if(status['done']==true) {
          if(status['error']!=null || status['ready']!=true) throw StateError('Quitar fondo empaquetado: $status');
          break;
        }
        if(DateTime.now().isAfter(bgDeadline)) throw StateError('Quitar fondo no respondió');
        await Future<void>.delayed(const Duration(milliseconds:100));
      }
      await engine.bytes('aiPreview',{'handle':handle,'width':32,'height':32});
      await engine.command({'op':'ai_apply','handle':handle,'job':bg['job']});
      await engine.command({'op':'undo','handle':handle});
      await engine.close();
      stdout.writeln('VELYNTORA_BACKGROUND_OK');
      stdout.writeln('VELYNTORA_SMOKE_OK');
      exit(0);
    } catch (e) {
      engine?.dispose();
      stderr.writeln(e);
      exit(1);
    }
  }
  runApp(const VelyntoraApp());
}

class VelyntoraApp extends StatelessWidget {
  const VelyntoraApp({super.key});
  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'Velyntora Drawing',
    debugShowCheckedModeBanner: false,
    theme: StudioTheme.light,
    home: const _Bootstrap(),
  );
}

class _Bootstrap extends StatefulWidget {
  const _Bootstrap();
  @override
  State<_Bootstrap> createState() => _BootstrapState();
}

class _BootstrapState extends State<_Bootstrap> {
  EditorController? controller;
  bool editing = false, hasDocument = false, recoveryReady = false;
  String? error;
  @override
  void initState() {
    super.initState();
    start();
  }

  Future<void> start() async {
    try {
      final engine = await EngineWorker.start();
      final c = EditorController(engine);
      await c.create(1200, 900);
      if (!mounted) {
        c.dispose();
        return;
      }
      setState(() => controller = c);
      WidgetsBinding.instance.addPostFrameCallback((_) {
        unawaited(setupRecovery(c));
      });
    } catch (e) {
      if (mounted) setState(() => error = e.toString());
    }
  }

  Future<void> setupRecovery(EditorController c) async {
    final available = await c.initializeRecovery();
    if (!mounted) return;
    if (available) {
      final restore = await showDialog<bool>(
        context: context,
        barrierDismissible: false,
        builder: (context) => PopScope(
          canPop: false,
          child: AlertDialog(
            title: const Text('Recuperar trabajo anterior'),
            content: const Text(
              'Hay una copia de recuperación de una sesión anterior. Puedes recuperar el proyecto y sus curvas pendientes o descartar estas copias.',
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.pop(context, false),
                child: const Text('Descartar copias'),
              ),
              FilledButton(
                onPressed: () => Navigator.pop(context, true),
                child: const Text('Recuperar'),
              ),
            ],
          ),
        ),
      );
      if (!mounted) return;
      if (restore == true) {
        try {
          await c.restoreRecovery();
          if (mounted) {
            setState(() {
              editing = true;
              hasDocument = true;
            });
          }
        } catch (e) {
          c.recoveryError = e.toString();
          c.settings();
          if (mounted) {
            ScaffoldMessenger.of(context).showSnackBar(
              SnackBar(
                content: Text('No se pudieron recuperar las copias: $e'),
              ),
            );
          }
          if (mounted) setState(() => recoveryReady = true);
          return;
        }
      } else {
        await c.clearRecovery();
      }
    }
    if (mounted) {
      c.startRecovery();
      setState(() => recoveryReady = true);
    }
  }

  @override
  void dispose() {
    controller?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (controller != null && recoveryReady) {
      if (editing) {
        return Workspace(
          controller: controller!,
          onHome: () => setState(() => editing = false),
        );
      }
      return DrawingHome(
        controller: controller!,
        hasDocument: hasDocument,
        onOpened: () => setState(() {
          editing = true;
          hasDocument = true;
        }),
      );
    }
    return Scaffold(
      body: Center(
        child: error != null
            ? Padding(
                padding: const EdgeInsets.all(32),
                child: SelectableText(
                  'No se pudo iniciar el motor de dibujo.\n\n$error',
                ),
              )
            : const CircularProgressIndicator(),
      ),
    );
  }
}
