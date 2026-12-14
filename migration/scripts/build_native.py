#!/usr/bin/env python3
"""Build the actual Rust library for the selected Flutter host, without root access."""
import argparse, os, pathlib, platform, shutil, subprocess
from prepare_ai import prepare
root=pathlib.Path(__file__).resolve().parents[1]
parser=argparse.ArgumentParser();parser.add_argument('platform',choices=['linux','windows','macos','android','ios','ios-simulator']);args=parser.parse_args()
def run(*command,**kwargs):subprocess.run(command,check=True,**kwargs)
def cargo(target=None):
    cmd=['cargo','build','--release','--locked','--manifest-path',str(root/'native/Cargo.toml')]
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
    arm=platform.machine() in ('arm64','aarch64')
    target='aarch64-apple-ios' if args.platform=='ios' else ('aarch64-apple-ios-sim' if arm else 'x86_64-apple-ios')
    library=cargo(target)/'libvelyntora_engine.a'
    config=root/'flutter/ios/Flutter/Rust.generated.xcconfig'
    framework=next(ai_root.rglob('onnxruntime.xcframework'))
    import plistlib
    info=plistlib.loads((framework/'Info.plist').read_bytes())
    simulator=args.platform=='ios-simulator'
    arch='arm64' if arm else 'x86_64'
    entry=next(x for x in info['AvailableLibraries'] if (x.get('SupportedPlatformVariant')=='simulator')==simulator and (arch if simulator else 'arm64') in x['SupportedArchitectures'] and x['SupportedPlatform']=='ios')
    folder=framework/entry['LibraryIdentifier']
    config.write_text('OTHER_LDFLAGS = $(inherited) -force_load "'+str(library)+'" -F"'+str(folder)+'" -framework onnxruntime -framework Accelerate -framework Foundation -weak_framework CoreML -lc++ -liconv\n')
else:
    path=cargo()
    filename={'linux':'libvelyntora_engine.so','windows':'velyntora_engine.dll','macos':'libvelyntora_engine.dylib'}[args.platform]
    output=root/'flutter/native';output.mkdir(exist_ok=True)
    shutil.copy2(path/filename,output/filename)
