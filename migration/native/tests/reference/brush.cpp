#include <fstream>
#include <iterator>
#include "engine/tools/brush/velyntora_brush/runtime/TipBrushEngine.hpp"
using namespace velyntora;
std::vector<unsigned char> read(const char* p){std::ifstream f(p,std::ios::binary);return {std::istreambuf_iterator<char>(f),{}};}
int main(){std::ofstream out("migration/native/tests/brush-reference.bin",std::ios::binary);
{Canvas c(64,48);for(int y=0;y<48;y++)for(int x=0;x<64;x++)c.pixels_[y*64+x]=(uint32_t(200+(x+y)%56)<<24)|(uint32_t((x*5)%256)<<16)|(uint32_t((y*7)%256)<<8)|uint32_t((x+y)*3%256);c.beginOpacityStroke();TipBrushEngine brush;
brush.tips=read("engine/tools/brush/velyntora_brush/aerografos/airbrush_soft/tip.bin");brush.texture=read("engine/tools/brush/velyntora_brush/aerografos/airbrush_soft/texture.bin");brush.parameters={0.1f,0.0f,1.0f,1.0f,0.0f,1.0f,0.0f,0.0f,0.0f,1.0f,0.0f,1.0f,1.0f};
brush.curves[0]={0.0f,0.0f,0.124498f,0.341365f,0.502008f,0.875502f,1.0f,1.0f};
brush.curves[1]={0.0f,0.0f,0.675298f,0.578529f,0.859438f,1.0f};
brush.curves[2]={0.0f,0.0f,1.0f,1.0f};
brush.stroke(c,8.5f,8.5f,45.5f,24.5f,12,0xffb03080,0.7f,0.2f,nullptr);brush.stroke(c,45.5f,24.5f,50.5f,40.5f,12,0xffb03080,0.7f,0.8f,nullptr);uint32_t id=100;out.write(reinterpret_cast<const char*>(&id),4);out.write(reinterpret_cast<const char*>(c.pixels_.data()),c.pixels_.size()*4);}
{Canvas c(64,48);for(int y=0;y<48;y++)for(int x=0;x<64;x++)c.pixels_[y*64+x]=(uint32_t(200+(x+y)%56)<<24)|(uint32_t((x*5)%256)<<16)|(uint32_t((y*7)%256)<<8)|uint32_t((x+y)*3%256);c.beginOpacityStroke();TipBrushEngine brush;
brush.tips=read("engine/tools/brush/velyntora_brush/tinta/ink_1_precision/tip.bin");brush.texture=read("engine/tools/brush/velyntora_brush/tinta/ink_1_precision/texture.bin");brush.parameters={0.15f,0.0f,1.0f,1.0f,1.0f,0.0f,0.0f,0.0f,0.0f,1.0f,0.0f,0.0f,1.0f};
brush.curves[0]={0.0f,1.0f,1.0f,0.526104f};
brush.curves[1]={0.0f,0.0f,1.0f,1.0f};
brush.curves[2]={0.0f,0.0f,1.0f,1.0f};
brush.stroke(c,8.5f,8.5f,45.5f,24.5f,12,0xffb03080,0.7f,0.2f,nullptr);brush.stroke(c,45.5f,24.5f,50.5f,40.5f,12,0xffb03080,0.7f,0.8f,nullptr);uint32_t id=103;out.write(reinterpret_cast<const char*>(&id),4);out.write(reinterpret_cast<const char*>(c.pixels_.data()),c.pixels_.size()*4);}
{Canvas c(64,48);for(int y=0;y<48;y++)for(int x=0;x<64;x++)c.pixels_[y*64+x]=(uint32_t(200+(x+y)%56)<<24)|(uint32_t((x*5)%256)<<16)|(uint32_t((y*7)%256)<<8)|uint32_t((x+y)*3%256);c.beginOpacityStroke();TipBrushEngine brush;
brush.tips=read("engine/tools/brush/velyntora_brush/marcadores/marker_chisel_smooth/tip.bin");brush.texture=read("engine/tools/brush/velyntora_brush/marcadores/marker_chisel_smooth/texture.bin");brush.parameters={0.04f,1.5708f,1.0f,1.0f,1.0f,0.0f,0.0f,0.0f,0.0f,1.0f,0.0f,0.0f,1.0f};
brush.curves[0]={0.126697f,1.0f,1.0f,0.115578f};
brush.curves[1]={0.0f,0.0f,0.0653266f,0.040201f,0.914573f,1.0f};
brush.curves[2]={0.0f,0.0f,1.0f,1.0f};
brush.stroke(c,8.5f,8.5f,45.5f,24.5f,12,0xffb03080,0.7f,0.2f,nullptr);brush.stroke(c,45.5f,24.5f,50.5f,40.5f,12,0xffb03080,0.7f,0.8f,nullptr);uint32_t id=108;out.write(reinterpret_cast<const char*>(&id),4);out.write(reinterpret_cast<const char*>(c.pixels_.data()),c.pixels_.size()*4);}
{Canvas c(64,48);for(int y=0;y<48;y++)for(int x=0;x<64;x++)c.pixels_[y*64+x]=(uint32_t(200+(x+y)%56)<<24)|(uint32_t((x*5)%256)<<16)|(uint32_t((y*7)%256)<<8)|uint32_t((x+y)*3%256);c.beginOpacityStroke();TipBrushEngine brush;
brush.tips=read("engine/tools/brush/velyntora_brush/crayones_pastel/pastel_texture_large/tip.bin");brush.texture=read("engine/tools/brush/velyntora_brush/crayones_pastel/pastel_texture_large/texture.bin");brush.parameters={0.1f,0.0f,0.75f,1.0f,0.0f,1.0f,0.0f,0.0f,0.0f,1.0f,1.0f,0.0f,1.0f};
brush.curves[0]={0.0f,0.0f,1.0f,1.0f};
brush.curves[1]={0.0f,0.698795f,0.396396f,0.871486f,1.0f,1.0f};
brush.curves[2]={0.0f,0.0f,1.0f,1.0f};
brush.stroke(c,8.5f,8.5f,45.5f,24.5f,12,0xffb03080,0.7f,0.2f,nullptr);brush.stroke(c,45.5f,24.5f,50.5f,40.5f,12,0xffb03080,0.7f,0.8f,nullptr);uint32_t id=111;out.write(reinterpret_cast<const char*>(&id),4);out.write(reinterpret_cast<const char*>(c.pixels_.data()),c.pixels_.size()*4);}
{Canvas c(64,48);for(int y=0;y<48;y++)for(int x=0;x<64;x++)c.pixels_[y*64+x]=(uint32_t(200+(x+y)%56)<<24)|(uint32_t((x*5)%256)<<16)|(uint32_t((y*7)%256)<<8)|uint32_t((x+y)*3%256);c.beginOpacityStroke();TipBrushEngine brush;
brush.tips=read("engine/tools/brush/velyntora_brush/carboncillo/charcoal_rock_soft/tip.bin");brush.texture=read("engine/tools/brush/velyntora_brush/carboncillo/charcoal_rock_soft/texture.bin");brush.parameters={0.1f,0.0f,1.0f,1.0f,1.0f,0.0f,0.0f,0.0f,0.0f,1.0f,0.0f,0.0f,1.0f};
brush.curves[0]={0.0f,0.783133f,1.0f,1.0f};
brush.curves[1]={0.0f,0.0f,0.0932203f,0.0436681f,0.758475f,1.0f};
brush.curves[2]={0.0f,0.0f,1.0f,1.0f};
brush.stroke(c,8.5f,8.5f,45.5f,24.5f,12,0xffb03080,0.7f,0.2f,nullptr);brush.stroke(c,45.5f,24.5f,50.5f,40.5f,12,0xffb03080,0.7f,0.8f,nullptr);uint32_t id=113;out.write(reinterpret_cast<const char*>(&id),4);out.write(reinterpret_cast<const char*>(c.pixels_.data()),c.pixels_.size()*4);}
{Canvas c(64,48);for(int y=0;y<48;y++)for(int x=0;x<64;x++)c.pixels_[y*64+x]=(uint32_t(200+(x+y)%56)<<24)|(uint32_t((x*5)%256)<<16)|(uint32_t((y*7)%256)<<8)|uint32_t((x+y)*3%256);c.beginOpacityStroke();TipBrushEngine brush;
brush.tips=read("engine/tools/brush/velyntora_brush/oleo/oils_bristle/tip.bin");brush.texture=read("engine/tools/brush/velyntora_brush/oleo/oils_bristle/texture.bin");brush.parameters={0.03f,0.0f,1.0f,1.0f,0.0f,0.0f,0.0f,1.0f,1.0f,1.0f,0.0f,0.0f,1.0f};
brush.curves[0]={0.0f,0.139738f,0.258197f,0.41048f,0.733606f,1.0f};
brush.curves[1]={0.0316456f,0.20524f,0.259494f,1.0f};
brush.curves[2]={0.0f,0.0f,1.0f,1.0f};
brush.stroke(c,8.5f,8.5f,45.5f,24.5f,12,0xffb03080,0.7f,0.2f,nullptr);brush.stroke(c,45.5f,24.5f,50.5f,40.5f,12,0xffb03080,0.7f,0.8f,nullptr);uint32_t id=117;out.write(reinterpret_cast<const char*>(&id),4);out.write(reinterpret_cast<const char*>(c.pixels_.data()),c.pixels_.size()*4);}
{Canvas c(64,48);for(int y=0;y<48;y++)for(int x=0;x<64;x++)c.pixels_[y*64+x]=(uint32_t(200+(x+y)%56)<<24)|(uint32_t((x*5)%256)<<16)|(uint32_t((y*7)%256)<<8)|uint32_t((x+y)*3%256);c.beginOpacityStroke();TipBrushEngine brush;
brush.tips=read("engine/tools/brush/velyntora_brush/acuarela/watercolor_fringe/tip.bin");brush.texture=read("engine/tools/brush/velyntora_brush/acuarela/watercolor_fringe/texture.bin");brush.parameters={0.09f,0.0f,1.0f,1.0f,0.0f,0.0f,0.0f,1.0f,0.5f,1.0f,0.0f,0.0f,1.0f};
brush.curves[0]={0.0f,0.0f,0.598394f,0.427884f,1.0f,1.0f};
brush.curves[1]={0.0f,0.0f,1.0f,1.0f};
brush.curves[2]={0.0f,0.0f,1.0f,1.0f};
brush.stroke(c,8.5f,8.5f,45.5f,24.5f,12,0xffb03080,0.7f,0.2f,nullptr);brush.stroke(c,45.5f,24.5f,50.5f,40.5f,12,0xffb03080,0.7f,0.8f,nullptr);uint32_t id=122;out.write(reinterpret_cast<const char*>(&id),4);out.write(reinterpret_cast<const char*>(c.pixels_.data()),c.pixels_.size()*4);}
{Canvas c(64,48);for(int y=0;y<48;y++)for(int x=0;x<64;x++)c.pixels_[y*64+x]=(uint32_t(200+(x+y)%56)<<24)|(uint32_t((x*5)%256)<<16)|(uint32_t((y*7)%256)<<8)|uint32_t((x+y)*3%256);c.beginOpacityStroke();TipBrushEngine brush;
brush.tips=read("engine/tools/brush/velyntora_brush/puntas_especiales/stamp_grass/tip.bin");brush.texture=read("engine/tools/brush/velyntora_brush/puntas_especiales/stamp_grass/texture.bin");brush.parameters={0.64f,0.0f,1.0f,1.0f,1.0f,0.0f,0.0f,0.0f,0.0f,1.0f,0.0f,0.0f,1.0f};
brush.curves[0]={0.0f,0.492462f,1.0f,1.0f};
brush.curves[1]={0.0f,0.0f,1.0f,1.0f};
brush.curves[2]={0.0f,0.0f,1.0f,1.0f};
brush.stroke(c,8.5f,8.5f,45.5f,24.5f,12,0xffb03080,0.7f,0.2f,nullptr);brush.stroke(c,45.5f,24.5f,50.5f,40.5f,12,0xffb03080,0.7f,0.8f,nullptr);uint32_t id=126;out.write(reinterpret_cast<const char*>(&id),4);out.write(reinterpret_cast<const char*>(c.pixels_.data()),c.pixels_.size()*4);}
{Canvas c(64,48);for(int y=0;y<48;y++)for(int x=0;x<64;x++)c.pixels_[y*64+x]=(uint32_t(200+(x+y)%56)<<24)|(uint32_t((x*5)%256)<<16)|(uint32_t((y*7)%256)<<8)|uint32_t((x+y)*3%256);c.beginOpacityStroke();TipBrushEngine brush;
brush.tips=read("engine/tools/brush/velyntora_brush/mezcla/blender_basic/tip.bin");brush.texture=read("engine/tools/brush/velyntora_brush/mezcla/blender_basic/texture.bin");brush.parameters={0.1f,0.0f,1.0f,1.0f,1.0f,0.0f,0.0f,1.0f,0.0f,1.0f,1.0f,0.0f,1.0f};
brush.curves[0]={0.0f,0.122271f,0.136546f,0.290033f,0.269076f,0.803493f,0.333333f,0.921397f,0.39759f,0.956332f,1.0f,1.0f};
brush.curves[1]={0.0f,0.15261f,0.060241f,0.261044f,0.88755f,1.0f};
brush.curves[2]={0.0f,0.0f,1.0f,1.0f};
brush.stroke(c,8.5f,8.5f,45.5f,24.5f,12,0xffb03080,0.7f,0.2f,nullptr);brush.stroke(c,45.5f,24.5f,50.5f,40.5f,12,0xffb03080,0.7f,0.8f,nullptr);uint32_t id=129;out.write(reinterpret_cast<const char*>(&id),4);out.write(reinterpret_cast<const char*>(c.pixels_.data()),c.pixels_.size()*4);}
}