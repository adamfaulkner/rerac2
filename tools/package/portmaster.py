#!/usr/bin/env python3
"""Build a muOS/PortMaster install ZIP from frozen ARM candidates."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile
import tomllib
import zipfile


REPO = Path(__file__).resolve().parents[2]
PORT = REPO / 'packaging/portmaster'
RELEASE_NOTICES = PORT / 'release-notices'
NOTICE_FILES = ('ThirdPartyNotices.txt', 'RustLibraryCopyright.html')
BRIDGE_FILES = (
    'seatd.aarch64', 'runtime/client.py', 'runtime/foreground.py', 'runtime/namespaces.py',
    'runtime/squashfs.py', 'runtime/weston.py', 'runtime/compat/libcrusty-cleanup.so',
    'runtime/framebuffer.py', 'runtime/compat/libfb-pan.so',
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


def release_metadata(candidate, tag):
    workspace = tomllib.loads((REPO / 'Cargo.toml').read_text())['workspace']['package']
    version = workspace['version']
    if not re.fullmatch(rf'handheld-v{re.escape(version)}-r[1-9][0-9]*', tag):
        raise ValueError(f'Expected a handheld-v{version}-rN release tag')
    commit = subprocess.check_output(['git', '-C', REPO, 'rev-parse', '--verify',
                                      f'refs/tags/{tag}^{{commit}}'], text=True).strip()
    if (candidate / 'commit.txt').read_text().strip() != commit:
        raise ValueError('The ARM candidate was built from a different source commit')
    if (candidate / 'source-status.txt').read_bytes() or (candidate / 'source.diff').read_bytes():
        raise ValueError('Build release binaries from a clean checkout of the tag')
    if subprocess.check_output(['git', '-C', REPO, 'status', '--porcelain', '--untracked-files=all']):
        raise ValueError('Package from a clean checkout of the tag')
    head = subprocess.check_output(['git', '-C', REPO, 'rev-parse', 'HEAD'], text=True).strip()
    if head != commit:
        raise ValueError('Package from the release tag')

    bom_path = RELEASE_NOTICES / 'rerac2.cdx.json'
    bom = json.loads(bom_path.read_text())
    facts = {item['name']: item['value'] for item in bom['metadata']['properties']}
    if facts['rerac2:build:cargo-lock-sha256'] != sha256(REPO / 'Cargo.lock'):
        raise ValueError('The dependency notices must be reviewed for this Cargo.lock')
    if facts['rerac2:build:rustc'] != (candidate / 'rustc.txt').read_text().splitlines()[0]:
        raise ValueError('The Rust notice must match the release toolchain')
    if bom['metadata']['component']['version'] != version:
        raise ValueError('The SBOM must match the workspace version')
    for name in NOTICE_FILES:
        if sha256(RELEASE_NOTICES / name) != facts[f'rerac2:build:{name}:sha256']:
            raise ValueError(f'Unexpected notice contents for {name}')
    return {'version': version, 'tag': tag, 'sbom_sha256': sha256(bom_path)}


def stage(candidate, bridge, root, program_cache=None, *, player_setup=False, release=None):
    port = root / 'rerac2'
    checksums = {}
    for line in (candidate / 'SHA256SUMS').read_text().splitlines():
        digest, name = line.split('  ', 1)
        checksums[name] = digest
    if player_setup and (candidate / 'build-options.txt').is_file():
        if 'qa=1' in (candidate / 'build-options.txt').read_text().splitlines():
            raise ValueError('The player package requires an engine without the QA feature')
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
    check_arm(port / 'runtime/compat/libfb-pan.so', program=False)
    # Keep the helper's shared-image guard on PortMaster's exact Westonpack path.
    squashfs = port / 'runtime/squashfs.py'
    code = squashfs.read_text()
    first_port_path = "Path('/mnt/sdcard/rerac/port/runtime.squashfs')"
    if code.count(first_port_path) != 1:
        raise ValueError('Unsupported bridge runtime lease layout')
    squashfs.write_text(code.replace(first_port_path, "Path('/mnt/mmc/MUOS/PortMaster/libs/weston_pkg_0.2.squashfs')"))

    shutil.copy2(PORT / 'ReRAC2.sh', root)
    for name in ('port.json', 'gameinfo.xml'):
        shutil.copy2(PORT / name, port)
    shutil.copy2(PORT / ('player-install.md' if player_setup else 'README.md'), port / 'README.md')
    if player_setup:
        shutil.copy2(PORT / 'disc_setup.py', port / 'runtime')
        metadata = json.loads((port / 'port.json').read_text())
        metadata['attr']['inst'] = ('Place one North American Going Commando PS2 v2.00 ISO in '
                                    'ports/rerac2-user/disc/ on the Ports card and launch ReRAC2 to extract it.')
        (port / 'port.json').write_text(json.dumps(metadata, indent=2) + '\n')
    for name in ('run-port.py', 'benchmark.py'):
        shutil.copy2(PORT / name, port / 'runtime')
    if program_cache is not None:
        entries = sorted(program_cache.glob('*.glbin'))
        total = 0
        with zipfile.ZipFile(port / 'program-cache.zip', 'w', compression=zipfile.ZIP_DEFLATED) as cache:
            for entry in entries:
                if entry.is_symlink() or not entry.is_file() or not re.fullmatch(r'[0-9a-f]{16}\.glbin', entry.name):
                    raise ValueError(f'Unexpected shader cache path {entry}')
                size = entry.stat().st_size
                with entry.open('rb') as data:
                    if not 24 <= size <= 4 * 1024 * 1024 or data.read(8) != b'RRCGLB01':
                        raise ValueError(f'Invalid shader cache entry {entry}')
                total += size
                if total > 24 * 1024 * 1024:
                    raise ValueError('Shader cache exceeds the 24 MiB handheld budget')
                cache.write(entry, entry.name)
    shutil.copy2(REPO / 'LICENSE', port / 'licenses/rerac2-ISC.txt')
    for notice in ('LICENSE.FiraMono.txt', 'LICENSE.OpenGOAL.txt'):
        shutil.copy2(PORT / 'licenses' / notice, port / 'licenses')
    for name in ('vendor/bevy_render', 'vendor/naga', 'vendor/wgpu-hal'):
        for license_file in (REPO / name).glob('LICENSE*'):
            shutil.copy2(license_file, port / 'licenses' / f'{Path(name).name}-{license_file.name}')
    if release:
        for name in NOTICE_FILES:
            shutil.copy2(RELEASE_NOTICES / name, port / 'licenses' / name)
    manifest = {
        'game': 'rac2', 'arch': 'aarch64', 'commit': (candidate / 'commit.txt').read_text().strip(),
        'engine_sha256': checksums['rerac2'], 'bridge_manifest_sha256': sha256(bridge / 'build-info.json'),
        'source_diff_sha256': sha256(candidate / 'source.diff') if (candidate / 'source.diff').is_file() else None,
    }
    if release:
        manifest['release'] = release
    if player_setup:
        manifest['state_layout'] = 1
        manifest['files'] = {
            path.relative_to(port).as_posix():
            {'size': path.stat().st_size, 'sha256': sha256(path)}
            for directory in ('engine', 'runtime')
            for path in sorted((port / directory).rglob('*')) if path.is_file()
        }
    (port / 'build.json').write_text(json.dumps(manifest, indent=2) + '\n')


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


def verify_player_zip(archive, root, paths):
    expected = {path.relative_to(root).as_posix(): path for path in paths}
    inventory = {}
    with zipfile.ZipFile(archive) as package:
        members = package.infolist()
        if sorted(member.filename for member in members) != sorted(expected):
            raise ValueError('PortMaster ZIP members differ from the staged package')
        for member in members:
            path = expected[member.filename]
            permissions = 0o755 if path.stat().st_mode & 0o111 else 0o644
            mode = member.external_attr >> 16
            if not stat.S_ISREG(mode) or stat.S_IMODE(mode) != permissions:
                raise ValueError(f'Wrong ZIP file mode for {member.filename}')
            with package.open(member) as stream:
                digest = hashlib.file_digest(stream, 'sha256').hexdigest()
            if member.file_size != path.stat().st_size or digest != sha256(path):
                raise ValueError(f'ZIP contents differ from staged file {member.filename}')
            inventory[member.filename] = {'size': member.file_size, 'sha256': digest,
                                          'mode': f'{permissions:04o}'}
    return inventory


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--device-check', action='store_true', help='package the standalone ReRAC2 ARM GLES probe')
    parser.add_argument('--player-setup', action='store_true', help='enable first-launch disc extraction and persistent player storage')
    parser.add_argument('--release-tag', help='package a clean ARM build with release notices and SBOM')
    parser.add_argument('--program-cache', type=Path, help='native Mali shader programs for RAM-backed startup reuse')
    parser.add_argument('arm_candidate', type=Path, help='ARM game candidate directory, or executable for --device-check')
    parser.add_argument('bridge_candidate', nargs='?', type=Path, help='frozen ReRAC bridge for the game build')
    parser.add_argument('output_directory', type=Path)
    args = parser.parse_args()
    if args.device_check and args.bridge_candidate is not None:
        parser.error('--device-check takes the probe and output directory')
    if args.player_setup and (args.device_check or args.program_cache is not None):
        parser.error('--player-setup requires the game package without a shader seed')
    if args.release_tag and not args.player_setup:
        parser.error('--release-tag requires --player-setup')
    if args.device_check and args.program_cache is not None:
        parser.error('--program-cache requires the game package')
    if not args.device_check and args.bridge_candidate is None:
        parser.error('a game build needs a bridge candidate')
    try:
        release = release_metadata(args.arm_candidate, args.release_tag) if args.release_tag else None
        args.output_directory.mkdir()
        archive = args.output_directory / ('rerac2setup.zip' if args.device_check else 'rerac2.zip')
        with tempfile.TemporaryDirectory(dir=args.output_directory) as temp:
            root = Path(temp) / 'port'
            root.mkdir()
            if args.device_check:
                stage_device_check(args.arm_candidate, root)
            else:
                stage(args.arm_candidate, args.bridge_candidate, root, args.program_cache,
                      player_setup=args.player_setup, release=release)
            temporary_zip = Path(temp) / archive.name
            paths = sorted(path for path in root.rglob('*') if path.is_file())
            with zipfile.ZipFile(temporary_zip, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=6) as package:
                for path in paths:
                    if args.player_setup:
                        member = zipfile.ZipInfo(path.relative_to(root).as_posix())
                        member.create_system = 3
                        member.compress_type = zipfile.ZIP_DEFLATED
                        member.external_attr = (0o100755 if path.stat().st_mode & 0o111 else 0o100644) << 16
                        with path.open('rb') as stream, package.open(member, 'w') as dest:
                            shutil.copyfileobj(stream, dest)
                    else:
                        package.write(path, path.relative_to(root))
            if args.player_setup:
                inventory = verify_player_zip(temporary_zip, root, paths)
                receipt = {'archive': archive.name, 'sha256': sha256(temporary_zip), 'files': inventory}
            temporary_zip.rename(archive)
        if args.player_setup:
            (args.output_directory / 'ZIP-CONTENTS.json').write_text(json.dumps(receipt, indent=2) + '\n')
        if release:
            shutil.copy2(RELEASE_NOTICES / 'rerac2.cdx.json', args.output_directory / 'rerac2.cdx.json')
        digest = receipt['sha256'] if args.player_setup else sha256(archive)
        (args.output_directory / 'SHA256SUMS').write_text(f'{digest}  {archive.name}\n')
        print(archive)
    except (OSError, ValueError, KeyError, zipfile.BadZipFile, subprocess.CalledProcessError) as error:
        parser.exit(1, f'PortMaster build failed: {error}\n')


if __name__ == '__main__':
    main()
