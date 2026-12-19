import 'package:material_ui/material_ui.dart';
import 'color_memory.dart';
import 'studio_theme.dart';

class ColorDialog extends StatefulWidget {
  const ColorDialog({super.key, required this.initial, required this.memory, required this.palette});
  final Color initial;
  final ColorMemory memory;
  final List<Color> palette;
  @override
  State<ColorDialog> createState() => _ColorDialogState();
}
class _ColorDialogState extends State<ColorDialog> {
  late HSVColor hsv;
  final hex = TextEditingController();
  final rgb = List.generate(3, (_) => TextEditingController());
  final form = GlobalKey<FormState>();
  Color get color => hsv.toColor();
  String code(Color c) => c.toARGB32().toRadixString(16).padLeft(8,'0').substring(2).toUpperCase();
  @override
  void initState() { super.initState(); hsv=HSVColor.fromColor(widget.initial); sync(); }
  @override
  void dispose() { hex.dispose(); for(final f in rgb) { f.dispose(); } super.dispose(); }
  void sync() {
    hex.text=code(color);
    final n=color.toARGB32();
    for(var i=0;i<3;i++) { rgb[i].text='${(n >> (16-i*8)) & 255}'; }
  }
  void choose(HSVColor value) => setState(() { hsv=value; sync(); });
  void fromHex(String value) {
    if(RegExp(r'^[0-9a-fA-F]{6}$').hasMatch(value)) {
      setState(() { hsv=HSVColor.fromColor(Color(0xff000000 | int.parse(value,radix:16))); });
      final n=color.toARGB32();
      for(var i=0;i<3;i++) { rgb[i].text='${(n >> (16-i*8)) & 255}'; }
    }
  }
  void fromRgb(String _) {
    final v=rgb.map((c)=>int.tryParse(c.text)).toList();
    if(v.any((n)=>n==null || n<0 || n>255)) return;
    setState(() { hsv=HSVColor.fromColor(Color(0xff000000 | (v[0]!<<16) | (v[1]!<<8) | v[2]!)); hex.text=code(color); });
  }
  Widget swatches(String label, List<int> values) => Column(crossAxisAlignment:CrossAxisAlignment.start, children:[
    Padding(padding:const EdgeInsets.symmetric(vertical:8),child:Text(label,style:const TextStyle(fontWeight:FontWeight.w600))),
    if(values.isEmpty) const Text('Todavía no hay colores',style:TextStyle(fontSize:12)),
    Wrap(spacing:6,runSpacing:6,children:[for(final n in values) Tooltip(message:'#${code(Color(n))}',child:InkWell(
      onTap:()=>choose(HSVColor.fromColor(Color(n))),
      child:Container(width:28,height:28,decoration:BoxDecoration(color:Color(n),borderRadius:BorderRadius.circular(5),border:Border.all(color:n==color.toARGB32()?StudioTheme.primary:const Color(0xffaaaaaa),width:n==color.toARGB32()?2:1))),
    ))]),
  ]);
  Widget component(String name, double value, ValueChanged<double> change, {double max=1}) => Row(children:[
    SizedBox(width:78,child:Text(name)), Expanded(child:Slider(value:value,min:0,max:max,onChanged:change)),
    SizedBox(width:48,child:Text(max==360?'${value.round()}°':'${(value*100).round()} %')),
  ]);
  @override
  Widget build(BuildContext context) => AlertDialog(
    title:const Text('Elegir color'),
    content:SizedBox(width:520,child:ConstrainedBox(constraints:BoxConstraints(maxHeight:MediaQuery.sizeOf(context).height*.65),child:SingleChildScrollView(child:Form(key:form,child:Column(mainAxisSize:MainAxisSize.min,crossAxisAlignment:CrossAxisAlignment.start,children:[
      LayoutBuilder(builder:(context,box) {
        const height=160.0;
        void point(Offset p) => choose(hsv.withSaturation((p.dx/box.maxWidth).clamp(0.0,1.0)).withValue((1-p.dy/height).clamp(0.0,1.0)));
        return GestureDetector(key:const Key('color-sv'),onPanDown:(d)=>point(d.localPosition),onPanUpdate:(d)=>point(d.localPosition),child:SizedBox(height:height,width:double.infinity,child:Stack(children:[
          Positioned.fill(child:DecoratedBox(decoration:BoxDecoration(gradient:LinearGradient(colors:[Colors.white,HSVColor.fromAHSV(1,hsv.hue,1,1).toColor()])))),
          const Positioned.fill(child:DecoratedBox(decoration:BoxDecoration(gradient:LinearGradient(begin:Alignment.topCenter,end:Alignment.bottomCenter,colors:[Colors.transparent,Colors.black])))),
          Positioned(left:(hsv.saturation*box.maxWidth-6).clamp(0.0,box.maxWidth-12),top:((1-hsv.value)*height-6).clamp(0.0,height-12),child:Container(width:12,height:12,decoration:BoxDecoration(shape:BoxShape.circle,border:Border.all(color:Colors.white,width:2),boxShadow:const[BoxShadow(color:Colors.black,blurRadius:2)]))),
        ])));
      }),
      const SizedBox(height:12),
      Container(height:12,decoration:const BoxDecoration(gradient:LinearGradient(colors:[Colors.red,Colors.yellow,Colors.green,Colors.cyan,Colors.blue,Colors.purple,Colors.red]))),
      component('Tono',hsv.hue,(v)=>choose(hsv.withHue(v)),max:360),
      component('Saturación',hsv.saturation,(v)=>choose(hsv.withSaturation(v))),
      component('Brillo',hsv.value,(v)=>choose(hsv.withValue(v))),
      Wrap(spacing:12,runSpacing:12,crossAxisAlignment:WrapCrossAlignment.center,children:[
        for(final item in [('Anterior',widget.initial),('Nuevo',color)]) Column(children:[Text(item.$1),Container(width:64,height:32,decoration:BoxDecoration(color:item.$2,border:Border.all(color:const Color(0xffaaaaaa)),borderRadius:BorderRadius.circular(5)))]),
        IconButton(tooltip:'Guardar o quitar favorito',onPressed:() async { await widget.memory.toggleFavorite(color.toARGB32()); if(mounted) setState(() {}); },icon:Icon(widget.memory.favorites.contains(color.toARGB32())?Icons.star:Icons.star_border,color:StudioTheme.primary)),
      ]),
      const SizedBox(height:12),
      Wrap(spacing:12,runSpacing:8,children:[
        SizedBox(width:140,child:TextFormField(key:const Key('color-hex'),controller:hex,decoration:const InputDecoration(labelText:'HEX',prefixText:'#'),onChanged:fromHex,validator:(v)=>RegExp(r'^[0-9a-fA-F]{6}$').hasMatch(v??'')?null:'Usa 6 dígitos HEX')),
        for(var i=0;i<3;i++) SizedBox(width:76,child:TextFormField(key:Key('color-${['r','g','b'][i]}'),controller:rgb[i],keyboardType:TextInputType.number,decoration:InputDecoration(labelText:['Rojo','Verde','Azul'][i]),onChanged:fromRgb,validator:(v){final n=int.tryParse(v??'');return n!=null && n>=0 && n<=255?null:'0–255';})),
      ]),
      swatches('Paleta',widget.palette.map((c)=>c.toARGB32()).toList()),
      swatches('Recientes',widget.memory.recent),
      swatches('Favoritos',widget.memory.favorites),
      if(widget.memory.sessionOnly) const Text('Los colores se conservarán durante esta sesión.',style:TextStyle(fontSize:12)),
    ]))))),
    actions:[TextButton(onPressed:()=>Navigator.pop(context),child:const Text('Cancelar')),FilledButton(onPressed:(){if(form.currentState!.validate()) Navigator.pop(context,color);},child:const Text('Aplicar'))],
  );
}
