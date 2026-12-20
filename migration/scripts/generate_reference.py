#!/usr/bin/env python3
"""Regenerate committed reference fixtures using the original C++ algorithms (g++ required)."""
from pathlib import Path
import subprocess
import tempfile
repo=Path(__file__).resolve().parents[2]
reference=repo/'migration/native/tests/reference'
with tempfile.TemporaryDirectory(prefix='velyntora-reference-') as tmp:
    tmp=Path(tmp)
    for name,source in [('adjust','ColorAdjustments.cpp'),('effect','PixelEffects.cpp')]:
        algorithm=(repo/'engine/core/effects'/source).read_text()
        algorithm='\n'.join(line for line in algorithm.splitlines() if not line.startswith('#include "'))
        if name=='effect':
            # PagedValues uses writable proxies; vector adaptation needs a reference here.
            algorithm=algorithm.replace('auto pixel = horizontal[','auto& pixel = horizontal[')
        cpp=tmp/(name+'.cpp')
        cpp.write_text((reference/(name+'-adapter.hpp')).read_text()+algorithm+'\n'+(reference/(name+'-driver.cpp')).read_text())
        binary=tmp/name
        subprocess.run(['g++','-std=c++17','-O2',str(cpp),'-o',str(binary)],check=True)
        (repo/'migration/native/tests'/(name+'-reference.bin')).write_bytes(subprocess.check_output([str(binary)]))
    binary=tmp/'brush'
    subprocess.run(['g++','-std=c++17','-O2','-I'+str(reference),'-I'+str(repo),str(reference/'brush.cpp'),str(repo/'engine/tools/brush/velyntora_brush/runtime/TipBrushEngine.cpp'),'-o',str(binary)],check=True)
    subprocess.run([str(binary)],cwd=repo,check=True)
