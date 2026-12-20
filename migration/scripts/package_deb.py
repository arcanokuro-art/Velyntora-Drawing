#!/usr/bin/env python3
"""Package an already-verified Linux x64 Flutter/Rust bundle as a Debian installer."""
import argparse
import os
import pathlib
import re
import shutil
import subprocess
import tempfile

parser = argparse.ArgumentParser()
parser.add_argument('--bundle', type=pathlib.Path, required=True)
parser.add_argument('--output', type=pathlib.Path, required=True)
parser.add_argument('--icon', type=pathlib.Path, required=True)
parser.add_argument('--build-number', type=int, default=os.environ.get('GITHUB_RUN_NUMBER'))
parser.add_argument('--build-attempt', type=int, default=os.environ.get('GITHUB_RUN_ATTEMPT', '1'))
args = parser.parse_args()
if args.build_number is None or args.build_number < 9 or args.build_attempt < 1:
    parser.error('Use --build-number >= 9 (automatic in GitHub Actions) and --build-attempt >= 1')
# Internal Debian revision only: every CI run can upgrade the preceding build.
debian_version = f'0~rustflutter+{args.build_number}.{args.build_attempt}'
bundle = args.bundle.resolve()
output = args.output.resolve()
icon = args.icon.resolve()
for name in ('velyntora_drawing', 'lib/libvelyntora_engine.so', 'lib/libflutter_linux_gtk.so', 'lib/libapp.so', 'data/flutter_assets/NOTICES.Z', 'lib/libonnxruntime.so', 'data/flutter_assets/assets/remove_ai/migan_pipeline_v2.onnx', 'data/flutter_assets/assets/background_ai/manifest.json', 'data/flutter_assets/assets/background_ai/model.part026'):
    if not (bundle / name).is_file():
        parser.error(f'Incomplete Linux bundle: {name}')
if not icon.is_file():
    parser.error('Missing application icon')
elf = subprocess.check_output(['readelf', '-h', str(bundle / 'velyntora_drawing')], text=True)
if 'Advanced Micro Devices X86-64' not in elf:
    parser.error('This Debian package requires the Linux x86-64 bundle')
# Ubuntu 22.04 is the build baseline. Reject accidental linkage against a
# newer GitHub runner before a package can reach users with older laptops.
for binary in bundle.rglob('*'):
    if not binary.is_file():
        continue
    with binary.open('rb') as stream:
        if stream.read(4) != b'\x7fELF':
            continue
    versions = subprocess.check_output(['readelf', '--version-info', str(binary)], text=True)
    for value in re.findall(r'GLIBC_(\d+(?:\.\d+)+)', versions):
        version = tuple(map(int, value.split('.')))
        version = version + (0,) * (3-len(version))
        if version > (2, 35, 0):
            parser.error(f'{binary.name} requires GLIBC {value}; rebuild on Ubuntu 22.04')
output.parent.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory(prefix='velyntora-deb-') as directory:
    root = pathlib.Path(directory)
    payload = root / 'opt/velyntora-drawing-pruebas'
    shutil.copytree(bundle, payload)
    paths = ['DEBIAN', 'usr/bin', 'usr/share/applications', 'usr/share/icons/hicolor/512x512/apps', 'usr/share/doc/velyntora-drawing-pruebas']
    for path in paths:
        (root / path).mkdir(parents=True, exist_ok=True)
    size = sum(p.stat().st_size for p in payload.rglob('*') if p.is_file())
    (root / 'DEBIAN/control').write_text(f'''Package: velyntora-drawing-pruebas
Version: {debian_version}
Section: graphics
Priority: optional
Architecture: amd64
Maintainer: Velyntora <zaskar.group@gmail.com>
Installed-Size: {(size + 1023) // 1024}
Depends: libc6 (>= 2.35), libgtk-3-0 (>= 3.24), libglib2.0-0 (>= 2.56), libstdc++6 (>= 11), libgcc-s1, libepoxy0, libegl1, libgl1, libcups2
Recommends: xdg-desktop-portal, xdg-desktop-portal-gtk | xdg-desktop-portal-gnome | xdg-desktop-portal-kde
Homepage: https://github.com/arcanokuro-art/Velyntora-Drawing
Description: Velyntora Drawing - prueba de migracion Rust y Flutter
 Editor de dibujo experimental para pantallas grandes.
 Incluye herramientas de dibujo, capas, objetos, efectos e IA sin conexion.
 Incluye proyectos, recuperacion, historial en disco e impresion nativa.
 Se instala por separado de otras ediciones de Velyntora Drawing.
''')
    (root / 'usr/bin/velyntora-drawing-pruebas').write_text('#!/bin/sh\nexec /opt/velyntora-drawing-pruebas/velyntora_drawing "$@"\n')
    desktop = root / 'usr/share/applications/app.velyntora.velyntora_drawing.desktop'
    desktop.write_text('''[Desktop Entry]
Type=Application
Name=Velyntora Drawing Pruebas
Comment=Editor de dibujo de pruebas con Rust y Flutter
Exec=velyntora-drawing-pruebas
Icon=velyntora-drawing-pruebas
Terminal=false
Categories=Graphics;2DGraphics;RasterGraphics;
StartupNotify=true
StartupWMClass=app.velyntora.velyntora_drawing
''')
    shutil.copy2(icon, root / 'usr/share/icons/hicolor/512x512/apps/velyntora-drawing-pruebas.png')
    (root / 'usr/share/doc/velyntora-drawing-pruebas/README').write_text('''Velyntora Drawing - Pruebas Rust + Flutter

Abrir desde el menu de aplicaciones: Velyntora Drawing Pruebas.
Comando: velyntora-drawing-pruebas
Desinstalar: sudo apt remove velyntora-drawing-pruebas

Esta es una compilacion experimental de la migracion Rust y Flutter.
Conserva copias de tus proyectos y revisa los limites documentados.
Los avisos de dependencias se conservan en:
/opt/velyntora-drawing-pruebas/data/flutter_assets/NOTICES.Z

Fuente y pendientes:
https://github.com/arcanokuro-art/Velyntora-Drawing/tree/codex/rust-flutter-migration/migration
''')
    for path in root.rglob('*'):
        if path.is_dir():
            path.chmod(0o755)
        elif path.is_file():
            path.chmod(0o644)
    (root / 'usr/bin/velyntora-drawing-pruebas').chmod(0o755)
    (payload / 'velyntora_drawing').chmod(0o755)
    if shutil.which('desktop-file-validate'):
        subprocess.run(['desktop-file-validate', str(desktop)], check=True)
    subprocess.run(['dpkg-deb', '--build', '--root-owner-group', '-Zxz', str(root), str(output)], check=True)
print(output)
