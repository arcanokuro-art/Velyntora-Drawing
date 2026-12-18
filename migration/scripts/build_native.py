#!/usr/bin/env python3
"""Build the actual Rust library for the selected Flutter host, without root access."""
import argparse, os, pathlib, shutil, subprocess, re
from prepare_ai import prepare
root=pathlib.Path(__file__).resolve().parents[1]
parser=argparse.ArgumentParser();parser.add_argument('platform',choices=['linux','windows','macos','android','ios','ios-simulator']);args=parser.parse_args()
def run(*command,**kwargs):subprocess.run(command,check=True,**kwargs)
def cargo(target=None, static_only=False):
    # iOS links ONNX Runtime in the final Xcode app. Do not attempt a Rust
    # cdylib link before that SDK is available to the linker.
    cmd=['cargo','rustc' if static_only else 'build','--release','--locked','--manifest-path',str(root/'native/Cargo.toml')]
    if static_only:cmd+=['--lib','--crate-type','staticlib']
    if target:run('rustup','target','add',target);cmd+=['--target',target]
    run(*cmd)
    return root/'native/target'/ (target or '') /'release'
ai_root=prepare(args.platform)
if args.platform=='android':
    output=root/'flutter/android/app/src/main/jniLibs';output.mkdir(parents=True,exist_ok=True)
    run('rustup','target','add','aarch64-linux-android','armv7-linux-androideabi','x86_64-linux-android')
    env=os.environ.copy();env['CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS']='-C link-arg=-Wl,-z,max-page-size=16384';env['CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS']='-C link-arg=-Wl,-z,max-page-size=16384'
    run('cargo','ndk','-t','arm64-v8a','-t','armeabi-v7a','-t','x86_64','--platform','26','-o',str(output),'build','--release','--locked','--manifest-path',str(root/'native/Cargo.toml'),env=env,cwd=root/'native')
elif args.platform.startswith('ios'):
    simulator=args.platform=='ios-simulator'
    if simulator:
        # Flutter's simulator bundle has both slices; a host-only Rust archive
        # silently leaves the other slice without its FFI implementation.
        libraries=[cargo(t, static_only=True)/'libvelyntora_engine.a' for t in ('aarch64-apple-ios-sim','x86_64-apple-ios')]
        library=root/'flutter/native/libvelyntora_engine_sim.a'
        library.parent.mkdir(exist_ok=True)
        run('xcrun','lipo','-create',*[str(p) for p in libraries],'-output',str(library))
    else:
        library=cargo('aarch64-apple-ios', static_only=True)/'libvelyntora_engine.a'
    config=root/'flutter/ios/Flutter/Rust.generated.xcconfig'
    framework=next(ai_root.rglob('onnxruntime.xcframework'))
    import plistlib
    info=plistlib.loads((framework/'Info.plist').read_bytes())
    wanted={'arm64','x86_64'} if simulator else {'arm64'}
    entry=next(x for x in info['AvailableLibraries'] if (x.get('SupportedPlatformVariant')=='simulator')==simulator and wanted.issubset(set(x['SupportedArchitectures'])) and x['SupportedPlatform']=='ios')
    folder=framework/entry['LibraryIdentifier']
    symbols=re.findall(r'pub (?:unsafe )?extern "C" fn (vly_\w+)',(root/'native/src/lib.rs').read_text())
    retain=' '.join('-Wl,-u,_'+symbol for symbol in symbols)
    config.write_text('OTHER_LDFLAGS = $(inherited) -force_load "'+str(library)+'" '+retain+' -force_load "'+str(folder/'onnxruntime.framework/onnxruntime')+'" -framework Accelerate -framework Foundation -weak_framework CoreML -lc++ -liconv\n')
elif args.platform=='macos':
    libraries=[cargo(t)/'libvelyntora_engine.dylib' for t in ('aarch64-apple-darwin','x86_64-apple-darwin')]
    output=root/'flutter/native/libvelyntora_engine.dylib'
    output.parent.mkdir(exist_ok=True)
    run('xcrun','lipo','-create',*[str(p) for p in libraries],'-output',str(output))
    run('install_name_tool','-id','@rpath/libvelyntora_engine.dylib',str(output))

else:
    path=cargo()
    filename={'linux':'libvelyntora_engine.so','windows':'velyntora_engine.dll','macos':'libvelyntora_engine.dylib'}[args.platform]
    output=root/'flutter/native';output.mkdir(exist_ok=True)
    shutil.copy2(path/filename,output/filename)
