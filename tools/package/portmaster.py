#!/usr/bin/env python3
"""Build a private muOS/PortMaster install ZIP from frozen ARM candidates."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile


REPO = Path(__file__).resolve().parents[2]
PORT = REPO / 'packaging/portmaster'
BRIDGE_FILES = (
    'seatd.aarch64', 'runtime/client.py', 'runtime/foreground.py', 'runtime/namespaces.py',
    'runtime/squashfs.py', 'runtime/weston.py', 'runtime/compat/libcrusty-cleanup.so',
    'licenses/rerac-ISC.txt', 'licenses/seatd-MIT.txt',
)


def sha256(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def check_arm(path, *, program):
    output = subprocess.check_output(['readelf', '-W', '-h', '-l', '-d', path], text=True,
                                     env={**os.environ, 'LC_ALL': 'C'})
    if 'AArch64' not in output or 'little endian' not in output:
        raise ValueError(f'{path} must be a little-endian AArch64 ELF')
    if program and '/lib/ld-linux-aarch64.so.1]' not in output:
        raise ValueError(f'{path} must use the muOS AArch64 GNU loader')
    if '(RPATH)' in output or '(RUNPATH)' in output:
        raise ValueError(f'Unexpected runtime library path in {path}')
    if program and not os.access(path, os.X_OK):
        raise ValueError(f'Missing executable permission on {path}')


def checked_copy(source, target, digest):
    if source.is_symlink() or not source.is_file() or sha256(source) != digest:
        raise ValueError(f'File differs from its frozen inventory: {source}')
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, target)


def stage(candidate, bridge, root):
    port = root / 'rerac2'
    checksums = {}
    for line in (candidate / 'SHA256SUMS').read_text().splitlines():
        digest, name = line.split('  ', 1)
        checksums[name] = digest
    shaders = sorted(name for name in checksums if name.startswith('assets/shaders/'))
    if not shaders or any(len(Path(name).parts) != 3 or not name.endswith('.wgsl') for name in shaders):
        raise ValueError('Expected the matching WGSL shader inventory')
    for name in ('rerac2', 'rerac2-extract'):
        checked_copy(candidate / name, port / 'engine' / name, checksums[name])
        check_arm(port / 'engine' / name, program=True)
    for name in shaders:
        checked_copy(candidate / name, port / 'engine' / name, checksums[name])

    bridge_info = json.loads((bridge / 'build-info.json').read_text())
    for name in BRIDGE_FILES:
        target = port / ('runtime/seatd.aarch64' if name == 'seatd.aarch64' else name)
        checked_copy(bridge / name, target, bridge_info['files'][name]['sha256'])
    check_arm(port / 'runtime/seatd.aarch64', program=True)
    check_arm(port / 'runtime/compat/libcrusty-cleanup.so', program=False)
    # Keep the helper's shared-image guard on PortMaster's exact Westonpack path.
    squashfs = port / 'runtime/squashfs.py'
    code = squashfs.read_text()
    first_port_path = "Path('/mnt/sdcard/rerac/port/runtime.squashfs')"
    if code.count(first_port_path) != 1:
        raise ValueError('Unsupported bridge runtime lease layout')
    squashfs.write_text(code.replace(first_port_path, "Path('/mnt/mmc/MUOS/PortMaster/libs/weston_pkg_0.2.squashfs')"))

    shutil.copy2(PORT / 'ReRAC2.sh', root)
    for name in ('README.md', 'port.json', 'gameinfo.xml'):
        shutil.copy2(PORT / name, port)
    shutil.copy2(PORT / 'run-port.py', port / 'runtime')
    shutil.copy2(REPO / 'LICENSE', port / 'licenses/rerac2-ISC.txt')
    for name in ('vendor/naga', 'vendor/wgpu-hal'):
        for license_file in (REPO / name).glob('LICENSE*'):
            shutil.copy2(license_file, port / 'licenses' / f'{Path(name).name}-{license_file.name}')
    (port / 'build.json').write_text(json.dumps({
        'game': 'rac2', 'arch': 'aarch64', 'commit': (candidate / 'commit.txt').read_text().strip(),
        'engine_sha256': checksums['rerac2'], 'bridge_manifest_sha256': sha256(bridge / 'build-info.json'),
    }, indent=2) + '\n')


def stage_device_check(probe, root):
    check_arm(probe, program=True)
    source = PORT / 'device-check'
    port = root / 'rerac2setup'
    (port / 'licenses').mkdir(parents=True)
    shutil.copy2(source / 'ReRAC2 Setup.sh', root)
    for name in ('README.md', 'port.json', 'gameinfo.xml', 'device-check.py'):
        shutil.copy2(source / name, port)
    shutil.copy2(probe, port / 'gles31-probe')
    shutil.copy2(REPO / 'LICENSE', port / 'licenses/rerac2-ISC.txt')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--device-check', action='store_true', help='package the standalone ReRAC2 ARM GLES probe')
    parser.add_argument('arm_candidate', type=Path, help='ARM game candidate directory, or executable for --device-check')
    parser.add_argument('bridge_candidate', nargs='?', type=Path, help='frozen ReRAC bridge for the game build')
    parser.add_argument('output_directory', type=Path)
    args = parser.parse_args()
    if args.device_check and args.bridge_candidate is not None:
        parser.error('--device-check takes the probe and output directory')
    if not args.device_check and args.bridge_candidate is None:
        parser.error('a game build needs a bridge candidate')
    try:
        args.output_directory.mkdir()
        archive = args.output_directory / ('rerac2setup.zip' if args.device_check else 'rerac2.zip')
        with tempfile.TemporaryDirectory(dir=args.output_directory) as temp:
            root = Path(temp) / 'port'
            root.mkdir()
            if args.device_check:
                stage_device_check(args.arm_candidate, root)
            else:
                stage(args.arm_candidate, args.bridge_candidate, root)
            temporary_zip = Path(temp) / archive.name
            with zipfile.ZipFile(temporary_zip, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=6) as package:
                for path in sorted(root.rglob('*')):
                    if path.is_file():
                        package.write(path, path.relative_to(root))
            temporary_zip.rename(archive)
        (args.output_directory / 'SHA256SUMS').write_text(f'{sha256(archive)}  {archive.name}\n')
        print(archive)
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(1, f'PortMaster build failed: {error}\n')


if __name__ == '__main__':
    main()
