#!/usr/bin/env python3
"""Fetch pinned offline inference assets at build time, never at app runtime."""
import argparse, hashlib, pathlib, shutil, tarfile, urllib.request, zipfile, time, io, json
ROOT = pathlib.Path(__file__).resolve().parents[1]
CACHE = ROOT / 'vendor/ai'
MODEL = '6f1f3530a1a2324b19752018ce756088b07973cda8d7d890034ace5c8a48c40b'
PINS = {
 'linux': ('onnxruntime-linux-x64-1.23.2.tgz', '1fa4dcaef22f6f7d5cd81b28c2800414350c10116f5fdd46a2160082551c5f9b'),
 'windows': ('onnxruntime-win-x64-1.23.2.zip', '0b38df9af21834e41e73d602d90db5cb06dbd1ca618948b8f1d66d607ac9f3cd'),
 'macos': ('onnxruntime-osx-universal2-1.23.2.tgz', '49ae8e3a66ccb18d98ad3fe7f5906b6d7887df8a5edd40f49eb2b14e20885809'),
 'android': ('onnxruntime-android-1.23.2.aar', '82048d1f462218adae4ba76477089ab0ba76093d84f733540066db1a8ba6b827'),
}
def digest(p):
 h=hashlib.sha256()
 with p.open('rb') as f:
  while b:=f.read(1024*1024): h.update(b)
 return h.hexdigest()
def fetch(name,url,sha=None):
 CACHE.mkdir(parents=True,exist_ok=True);p=CACHE/name
 if p.exists() and sha and digest(p)==sha:return p
 tmp=p.with_suffix(p.suffix+'.download')
 for attempt in range(3):
  try:
   with urllib.request.urlopen(url,timeout=60) as response,tmp.open('wb') as output:
    shutil.copyfileobj(response,output,1024*1024)
   if sha and digest(tmp)!=sha:raise ValueError(f'SHA-256 mismatch: {name}')
   tmp.replace(p);print(f'{name}: sha256 {digest(p)}',flush=True);return p
  except Exception:
   tmp.unlink(missing_ok=True)
   if attempt==2:raise
   time.sleep(2)
def copy(src,dst):
 dst.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(src,dst)
def prepare(target):
 assets=ROOT/'flutter/assets/remove_ai';assets.mkdir(parents=True,exist_ok=True)
 model=fetch('migan_pipeline_v2.onnx','https://huggingface.co/andraniksargsyan/migan/resolve/1538c135034b8cfe7a8472f34d09c8a5a45b17a7/migan_pipeline_v2.onnx',MODEL)
 copy(model,assets/model.name)
 background=fetch('birefnet-lite-fp32.onnx',
  'https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/de15b22ba131738a16dff04aab8bdf8dc32e3ac1/onnx/model.onnx',
  '5600024376f572a557870a5eb0afb1e5961636bef4e1e22132025467d0f03333')
 # Small asset chunks avoid allocating a 224 MB Dart buffer during extraction.
 parts=ROOT/'flutter/assets/background_ai';parts.mkdir(parents=True,exist_ok=True)
 names=[]
 with background.open('rb') as stream:
  while chunk:=stream.read(8*1024*1024):
   name=f'model.part{len(names):03d}';(parts/name).write_bytes(chunk);names.append(name)
 (parts/'manifest.json').write_text(json.dumps({'bytes':224005088,'parts':names,'model':'BiRefNet Lite FP32'}))
 copy(ROOT/'licenses/BiRefNet-LICENSE.txt',assets/'BiRefNet-LICENSE.txt')
 copy(ROOT.parent/'engine/tools/remove_ai/assets/remove_ai/MI-GAN-LICENSE.txt',assets/'MI-GAN-LICENSE.txt')
 license_file=fetch('ONNX-Runtime-LICENSE.txt','https://raw.githubusercontent.com/microsoft/onnxruntime/v1.23.2/LICENSE','2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c')
 copy(license_file,assets/'ONNX-Runtime-LICENSE.txt')
 if target.startswith('ios'):
  # The CocoaPods download host currently has an invalid certificate. Use
  # Microsoft's signed NuGet package, which contains the same C API 23 SDK.
  # Both the complete package and the nested XCFramework archive are pinned.
  p=fetch('Microsoft.ML.OnnxRuntime.1.23.2.nupkg',
   'https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/1.23.2/microsoft.ml.onnxruntime.1.23.2.nupkg',
   '25fe172f7fcdf34f2b5b02c8b997f6b88abc282956849d4af4335af23d0c4e4a')
  out=CACHE/'ios-1.23.2';out.mkdir(exist_ok=True)
  with zipfile.ZipFile(p) as package:
   nested=package.read('runtimes/ios/native/onnxruntime.xcframework.zip')
  if hashlib.sha256(nested).hexdigest()!='60cd467b88cbe61142dd3f9f6c1e5f4e1d88e3c48a943335aea7587324d48bb6':
   raise ValueError('iOS XCFramework SHA-256 mismatch')
  with zipfile.ZipFile(io.BytesIO(nested)) as archive:archive.extractall(out)
  return out
 name,sha=PINS[target]
 url=(f'https://repo.maven.apache.org/maven2/com/microsoft/onnxruntime/onnxruntime-android/1.23.2/{name}' if target=='android' else f'https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/{name}')
 p=fetch(name,url,sha);out=CACHE/target;out.mkdir(exist_ok=True)
 if p.suffix=='.tgz':
  with tarfile.open(p) as archive:archive.extractall(out,filter='data')
 else:
  with zipfile.ZipFile(p) as archive:archive.extractall(out)
 native=ROOT/'flutter/native';native.mkdir(exist_ok=True)
 if target=='android':
  for abi in ['arm64-v8a','armeabi-v7a','x86_64']:
   copy(out/f'jni/{abi}/libonnxruntime.so',ROOT/f'flutter/android/app/src/main/jniLibs/{abi}/libonnxruntime.so')
 elif target=='linux':
  folder=next(out.glob('onnxruntime-*/lib'))
  # Copy actual bytes so CMake does not leave a dangling versioned symlink.
  copy(folder/'libonnxruntime.so',native/'libonnxruntime.so')
  for p in folder.glob('libonnxruntime_providers_shared.so'):copy(p,native/p.name)
 elif target=='windows':
  folder=next(out.glob('onnxruntime-*/lib'))
  for p in folder.glob('*.dll'):copy(p,native/p.name)
 else:
  folder=next(out.glob('onnxruntime-*/lib'))
  copy(folder/'libonnxruntime.dylib',native/'libonnxruntime.dylib')
 return out
if __name__=='__main__':
 parser=argparse.ArgumentParser();parser.add_argument('platform',choices=[*PINS,'ios','ios-simulator']);prepare(parser.parse_args().platform)
