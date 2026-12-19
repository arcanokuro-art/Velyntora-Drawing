import 'dart:io';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:velyntora_drawing/editor/color_dialog.dart';
import 'package:velyntora_drawing/editor/color_memory.dart';

void main() {
  test('recent and favorite colors persist, deduplicate, and remain bounded',() async {
    final dir=await Directory.systemTemp.createTemp('drawing-colors-');
    try {
      final file=File('${dir.path}/colors.json');
      final memory=ColorMemory(file:file);
      await memory.load();
      for(var i=0;i<30;i++) { await memory.remember(0xff000000+i); await memory.toggleFavorite(0xff000000+i); }
      await memory.remember(0xff00001d);
      expect(memory.recent.length,12);
      expect(memory.favorites.length,24);
      final restored=ColorMemory(file:file);
      await restored.load();
      expect(restored.recent,memory.recent);
      expect(restored.favorites,memory.favorites);
      await file.writeAsString('{invalid json');
      final invalid=ColorMemory(file:file);
      await invalid.load();
      expect(invalid.recent,isEmpty);
      await invalid.remember(0xff112233);
      expect(invalid.recent,[0xff112233]);
    } finally { await dir.delete(recursive:true); }
  });
  for(final width in [380.0,1000.0]) {
    testWidgets('visual picker validates HEX, syncs RGB, and applies only on confirmation at $width',(tester) async {
      tester.view.physicalSize=Size(width,900);
      tester.view.devicePixelRatio=1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      Color? result;
      await tester.pumpWidget(MaterialApp(home:Builder(builder:(context)=>Scaffold(body:TextButton(onPressed:() async {
        result=await showDialog<Color>(context:context,builder:(_)=>ColorDialog(initial:Colors.black,memory:ColorMemory(),palette:const [Colors.black,Colors.white]));
      },child:const Text('Abrir'))))));
      await tester.tap(find.text('Abrir'));await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const Key('color-hex')));
      await tester.enterText(find.byKey(const Key('color-hex')),'8844CC');await tester.pump();
      expect(tester.widget<TextFormField>(find.byKey(const Key('color-r'))).controller!.text,'136');
      expect(result,isNull);
      await tester.enterText(find.byKey(const Key('color-hex')),'INVALID');
      await tester.tap(find.text('Aplicar'));await tester.pumpAndSettle();
      expect(find.text('Usa 6 dígitos HEX'),findsOneWidget);expect(result,isNull);
      await tester.enterText(find.byKey(const Key('color-hex')),'8844CC');
      await tester.tap(find.text('Aplicar'));await tester.pumpAndSettle();
      expect(result,const Color(0xff8844cc));expect(tester.takeException(),isNull);
      result=null;
      await tester.tap(find.text('Abrir'));await tester.pumpAndSettle();
      await tester.tapAt(tester.getCenter(find.byKey(const Key('color-sv'))));await tester.pump();
      await tester.tap(find.text('Cancelar'));await tester.pumpAndSettle();
      expect(result,isNull);
    });
  }
}
