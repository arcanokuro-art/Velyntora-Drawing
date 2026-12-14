#!/usr/bin/env python3
"""Check the actual packaged Apple binaries, including each simulator slice."""
import argparse, pathlib, plistlib, re, subprocess
parser=argparse.ArgumentParser()
parser.add_argument('app',type=pathlib.Path)
parser.add_argument('platform',choices=['macos','ios-simulator'])
args=parser.parse_args()
root=pathlib.Path(__file__).resolve().parents[1]
expected={'_'+s for s in re.findall(r'pub (?:unsafe )?extern "C" fn (vly_\w+)',(root/'native/src/lib.rs').read_text())}
if not expected:raise SystemExit('No FFI declarations found')
if args.platform=='macos':
 binaries=[args.app/'Contents/Frameworks/libvelyntora_engine.dylib']
 runtime=args.app/'Contents/Frameworks/libonnxruntime.dylib'
 for arch in ['arm64','x86_64']:
  exported=subprocess.check_output(['xcrun','nm','-arch',arch,'-gU',str(runtime)],text=True)
  if not any(line.split()[-1]=='_OrtGetApiBase' for line in exported.splitlines() if line.split()):
   raise SystemExit(f'ONNX Runtime lacks the {arch} C API')
else:
 info=plistlib.loads((args.app/'Info.plist').read_bytes())
 binaries=[args.app/info['CFBundleExecutable'],*args.app.glob('*.debug.dylib')]
for arch in ['arm64','x86_64']:
 found=set()
 for binary in binaries:
  slices=subprocess.check_output(['xcrun','lipo','-archs',str(binary)],text=True).split()
  if arch not in slices:continue
  symbols=subprocess.check_output(['xcrun','nm','-arch',arch,'-gU',str(binary)],text=True)
  found.update(line.split()[-1] for line in symbols.splitlines() if line.split())
 missing=sorted(expected-found)
 if missing:raise SystemExit(f'{args.platform} {arch} lacks FFI definitions: {missing}')
 print(f'{args.platform}: {arch}, {len(expected)} FFI exports verified')
