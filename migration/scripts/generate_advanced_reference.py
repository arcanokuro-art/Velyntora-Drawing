#!/usr/bin/env python3
"""Regenerate additional effect fixtures by compiling the unmodified C++ sources."""
import json
from pathlib import Path
import subprocess
import tempfile
repo=Path(__file__).resolve().parents[2]
source=repo/'migration/native/tests/reference/advanced-driver.cpp'
cases=[]
for masked in [False,True]:
 for family,count in [('blur',4),('distortion',5),('artistic',7),('render',5),('object',3),('utility',8)]:
  for kind in range(count):
   for variant in range(2):
    if family=='blur':args=dict(amount=3 if variant==0 else (8 if kind==0 else 32),angle=-37 if variant==0 else 120,cx=23 if variant==0 else 100,cy=71 if variant==0 else 0)
    elif family=='distortion':args=dict(amount=43 if variant==0 else -73,size=83 if variant==0 else 9,angle=29 if variant==0 else -145,cx=19 if variant==0 else 50,cy=78 if variant==0 else 50)
    elif family=='artistic':args=dict(strength=(9 if variant==0 else 32) if kind==0 else (63 if variant==0 else 100),radius=2 if variant==0 else (4 if kind==5 else 8),threshold=80 if variant==0 else 2)
    elif family=='render':args=dict(scale=(3 if variant==0 else 1),detail=7 if variant==0 else 55,seed=117 if variant==0 else 0,first=0x80f030a0,second=0x4004aa33 if variant==0 else 0)
    elif family=='object':args=dict(amount=(2 if variant==0 else 6) if kind==0 else (3 if variant==0 else 16),tolerance=100 if variant==0 else 0,color=0x709080e0,option=variant==0)
    else:args=dict(amount=17 if variant==0 else 31,size=(3 if kind==4 else 4) if variant==0 else (2 if kind==4 else 8),parameter=(-33 if variant==0 else 140) if kind in [0,6] else (100 if variant==0 else 0))
    cases.append(dict(family=family,kind=kind,masked=masked,**args))
headers='\n'.join('#include "velyntora/'+s+'Effects.hpp"' for s in ['Blur','Distortion','Artistic','Render','Object','Utility'])
main='''
#include <cstdio>
#include <iostream>
int main(){using namespace velyntora;constexpr int w=13,h=9;tiles::LayerPixels p(w*h);std::vector<std::uint8_t> mask(w*h);
for(int i=0;i<w*h;i++){std::uint32_t a=i%11==0?0:64+i*13%192;p[i]=(a<<24)|(std::uint32_t(i*17%256)<<16)|(std::uint32_t(i*29%256)<<8)|std::uint32_t(i*7%256);mask[i]=i%3!=0;}
std::cout<<"[";bool first=true;
'''
for case in cases:
 fam=case['family'];kind=case['kind'];fields={k:v for k,v in case.items() if k not in ['family','kind','masked']}
 order={'blur':['amount','angle','cx','cy'],'distortion':['amount','size','angle','cx','cy'],'artistic':['strength','radius','threshold'],'render':['scale','detail','seed','first','second'],'object':['amount','tolerance','color','option'],'utility':['amount','size','parameter']}[fam]
 params=','.join(str(fields[k]).lower()+('U' if k in ['seed','first','second','color'] else '') for k in order)
 call=f'{fam}Effect('+('w,h' if fam=='render' else 'p,w,h')+f',{kind},{params}'+(', &mask' if fam=='object' and case['masked'] else '')+')'
 meta=json.dumps(case,separators=(',',':'))[:-1]
 main+='''{auto out='''+call+''';if(!first)std::cout<<",";first=false;std::cout<<R"JSON('''+meta+''',"pixels":[)JSON";for(int i=0;i<w*h;i++){if(i)std::cout<<",";auto n='''+('(!mask[i]?std::uint32_t(p[i]):std::uint32_t(out[i]))' if case['masked'] else 'std::uint32_t(out[i])')+''';std::cout<<n;}std::cout<<"]}";}\n'''
main+='std::cout<<"]";}\n'
source.write_text(headers+main)
with tempfile.TemporaryDirectory(prefix='velyntora-effects-') as tmp:
 binary=Path(tmp)/'reference'
 cpp=[repo/'engine/core/effects'/f'{n}Effects.cpp' for n in ['Blur','Distortion','Artistic','Render','Object','Utility']]
 subprocess.run(['g++','-std=c++20','-O2','-I'+str(repo/'engine/core/include'),str(source),*map(str,cpp),'-o',str(binary)],check=True)
 data=subprocess.check_output([str(binary)])
 rows=json.loads(data)
 (repo/'migration/native/tests/advanced-reference.json').write_text(json.dumps(rows,separators=(',',':'))+'\n')
 print(f'{len(rows)} cases, {len(rows)*13*9} reference pixels generated from original C++')
