import 'package:material_ui/material_ui.dart';

import 'editor/controller.dart';
import 'editor/workspace.dart';
import 'engine/worker.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(const VelyntoraApp());
}

class VelyntoraApp extends StatelessWidget {
  const VelyntoraApp({super.key});
  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'Velyntora Drawing',
    debugShowCheckedModeBanner: false,
    theme: ThemeData.dark(useMaterial3: true).copyWith(
      scaffoldBackgroundColor: const Color(0xff2b2b2b),
      colorScheme: ColorScheme.fromSeed(
        seedColor: const Color(0xff9ce8d5),
        brightness: Brightness.dark,
      ),
    ),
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
    } catch (e) {
      if (mounted) setState(() => error = e.toString());
    }
  }

  @override
  void dispose() {
    controller?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (controller != null) return Workspace(controller: controller!);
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
