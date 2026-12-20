import 'dart:io';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:velyntora_drawing/editor/controller.dart';
import 'package:velyntora_drawing/editor/ai_dialog.dart';
import 'package:velyntora_drawing/editor/background_model.dart';
import 'package:velyntora_drawing/engine/worker.dart';

void main() {
  test('active layer preview stays transparent above an opaque background',() async {
    final c=EditorController(await EngineWorker.start());
    try {
      await c.create(32,24);
      await c.layer('add',c.active);
      final isolated=await c.engine.bytes('activeLayerPreview',{'handle':c.handle,'width':32,'height':24});
      final composed=await c.engine.bytes('render',{'handle':c.handle,'width':32,'height':24});
      expect(isolated.every((b)=>b==0),isTrue);
      expect(composed[3],255);
    } finally {c.dispose();await c.closed;}
  });
  testWidgets('background dialog has no paint mask and Cancel preserves the document',(tester) async {
    tester.view.physicalSize=const Size(1000,800);tester.view.devicePixelRatio=1;
    addTearDown(tester.view.resetPhysicalSize);addTearDown(tester.view.resetDevicePixelRatio);
    late EditorController c;
    late List<int> before;
    await tester.runAsync(() async {c=EditorController(await EngineWorker.start());await c.create(64,48);before=await c.save();});
    await tester.pumpWidget(MaterialApp(home:Builder(builder:(context)=>Scaffold(body:TextButton(onPressed:()=>showDialog<void>(context:context,barrierDismissible:false,builder:(_)=>AiDialog(controller:c,background:true)),child:const Text('Abrir'))))));
    await tester.tap(find.text('Abrir'));
    for(var i=0;i<15;i++) {await tester.runAsync(()=>Future<void>.delayed(const Duration(milliseconds:10)));await tester.pump(const Duration(milliseconds:16));}
    expect(find.text('Quitar fondo · BiRefNet Lite'),findsOneWidget);
    expect(find.text('Deshacer máscara'),findsNothing);
    expect(find.text('Quitar fondo'),findsOneWidget);
    await tester.tap(find.text('Cancelar'));
    for(var i=0;i<15;i++) {await tester.runAsync(()=>Future<void>.delayed(const Duration(milliseconds:10)));await tester.pump(const Duration(milliseconds:16));}
    expect(find.byType(AiDialog),findsNothing);
    await tester.runAsync(() async {expect(await c.save(),before);});
    expect(tester.takeException(),isNull);
    await tester.pumpWidget(const SizedBox());await tester.runAsync(() async {c.dispose();await c.closed;});
  });
  testWidgets('bundled FP32 model installs in chunks, reuses verified files and repairs corruption',(tester) async {
    await tester.runAsync(() async {
      final dir=await Directory.systemTemp.createTemp('drawing-background-');
      final c=EditorController(await EngineWorker.start());
      try {
        await c.create(8,8);
        var count=0;
        final path=await BackgroundModel.install(c.engine,handle:c.handle,directory:dir,progress:(_)=>count++);
        expect(await File(path).length(),BackgroundModel.bytes);
        expect(count,27);
        final modified=await File(path).lastModified();
        expect(await BackgroundModel.install(c.engine,handle:c.handle,directory:dir),path);
        expect(await File(path).lastModified(),modified);
        final stream=await File(path).open(mode:FileMode.append);
        await stream.setPosition(10);final old=await stream.readByte();
        await stream.setPosition(10);await stream.writeByte(old^255);await stream.close();
        final verified=await c.engine.command({'op':'ai_model_check','handle':c.handle,'model':path});
        expect(verified['valid'],isFalse);
        await BackgroundModel.install(c.engine,handle:c.handle,directory:dir);
        expect((await c.engine.command({'op':'ai_model_check','handle':c.handle,'model':path}))['valid'],isTrue);
      } finally {c.dispose();await c.closed;await dir.delete(recursive:true);}
    });
  });
}
