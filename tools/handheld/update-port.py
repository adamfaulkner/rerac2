#!/usr/bin/env python3
"""Update a ReRAC2 PortMaster installation from a frozen ARM candidate."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tempfile
import zipfile

from update_port_remote import ENGINE, ENGINE_CACHE, LAUNCHER, PROGRAM_CACHE, SHADER, sha256, update_order


REPO = Path(__file__).resolve().parents[2]


def snapshot(candidate, include_launcher, program_cache=None, engine_cache=None):
    files, paths = {}, {}
    for line in (candidate / 'SHA256SUMS').read_text().splitlines():
        digest, name = line.split('  ', 1)
        if name != ENGINE and not SHADER.fullmatch(name):
            continue
        path = candidate / name
        if (name in files or not re.fullmatch(r'[0-9a-f]{64}', digest)
                or path.is_symlink() or not path.is_file() or sha256(path) != digest):
            raise ValueError(f'Candidate file does not match its manifest: {path}')
        files[name] = {'sha256': digest, 'size': path.stat().st_size}
        paths[name] = path
    if ENGINE not in paths or not any(SHADER.fullmatch(name) for name in files):
        raise ValueError('Expected a frozen ARM engine and shaders.')
    with paths[ENGINE].open('rb') as stream:
        header = stream.read(20)
    if header[:6] != b'\x7fELF\x02\x01' or int.from_bytes(header[18:20], 'little') != 183:
        raise ValueError('Expected a little-endian AArch64 engine.')
    if include_launcher:
        for name in LAUNCHER:
            path = REPO / 'packaging/portmaster' / Path(name).name
            files[name] = {'sha256': sha256(path), 'size': path.stat().st_size}
            paths[name] = path
    if program_cache is not None:
        with zipfile.ZipFile(program_cache) as seed:
            entries = seed.infolist()
            if (not entries or len({entry.filename for entry in entries}) != len(entries)
                    or sum(entry.file_size for entry in entries) > 24 * 1024 * 1024):
                raise ValueError('Invalid shader program seed inventory.')
            for entry in entries:
                if (not re.fullmatch(r'[0-9a-f]{16}\.glbin', entry.filename)
                        or not 24 <= entry.file_size <= 4 * 1024 * 1024):
                    raise ValueError(f'Invalid shader program seed entry {entry.filename}')
                with seed.open(entry) as program:
                    if program.read(8) != b'RRCGLB01':
                        raise ValueError(f'Invalid shader program seed data in {entry.filename}')
            if damaged := seed.testzip():
                raise ValueError(f'Damaged shader program seed entry {damaged}')
        files[PROGRAM_CACHE] = {'sha256': sha256(program_cache), 'size': program_cache.stat().st_size}
        paths[PROGRAM_CACHE] = program_cache
    if engine_cache is not None:
        with paths[ENGINE].open('rb') as binary:
            header = hashlib.sha256(binary.read(64 * 1024)).hexdigest()
        manifest = {'engine_header': header, 'engine_size': files[ENGINE]['size'],
                    'shaders': {Path(name).name: entry['sha256'] for name, entry in files.items()
                                if SHADER.fullmatch(name)}}
        with zipfile.ZipFile(engine_cache) as archive:
            if sorted(archive.namelist()) != ['engine.squashfs', 'manifest.json']:
                raise ValueError('Invalid engine cache inventory.')
            image = archive.getinfo('engine.squashfs')
            if not 4 <= image.file_size <= 96 * 1024 * 1024 or image.compress_type != zipfile.ZIP_STORED:
                raise ValueError('Invalid engine cache image.')
            if (archive.getinfo('manifest.json').file_size > 16 * 1024
                    or json.loads(archive.read('manifest.json')) != manifest):
                raise ValueError('Engine cache does not match the ARM candidate.')
            with archive.open(image) as data:
                if data.read(4) != b'hsqs':
                    raise ValueError('Engine cache is missing its SquashFS header.')
            if damaged := archive.testzip():
                raise ValueError(f'Damaged engine cache entry {damaged}')
        files[ENGINE_CACHE] = {'sha256': sha256(engine_cache), 'size': engine_cache.stat().st_size}
        paths[ENGINE_CACHE] = engine_cache
    return files, paths


def call(command, request, paths=()):
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        try:
            child.stdin.write(json.dumps(request).encode() + b'\n')
            for path in paths:
                with path.open('rb') as stream:
                    shutil.copyfileobj(stream, child.stdin, length=1024 * 1024)
        except BrokenPipeError:
            pass  # The receiver reports its preflight error on stderr.
        finally:
            try:
                child.stdin.close()
            except BrokenPipeError:
                pass
        reply = child.stdout.read()
        if child.wait():
            raise RuntimeError('The SSH update command failed.')
    return json.loads(reply)


def engine_payload(source, prior_hash, base, scratch, can_compress):
    if not can_compress:
        return source, 'raw'
    if base and base.is_file() and sha256(base) == prior_hash:
        patch = scratch / 'engine-patch.zst'
        subprocess.run(['zstd', '-q', '-3', '-T1', f'--patch-from={base}', str(source), '-o', str(patch)], check=True)
        if patch.stat().st_size < source.stat().st_size:
            return patch, 'patch'
    packed = scratch / 'engine.zst'
    subprocess.run(['zstd', '-q', '-3', '-T1', str(source), '-o', str(packed)], check=True)
    if packed.stat().st_size < source.stat().st_size:
        return packed, 'zstd'
    return source, 'raw'


def find_base(candidate, digest):
    needle = f'{digest}  {ENGINE}'
    for manifest in sorted(candidate.parent.glob('*/SHA256SUMS')):
        if needle in manifest.read_text().splitlines():
            return manifest.parent / ENGINE
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('host', help='SSH host or alias for the RG40XX H')
    parser.add_argument('candidate', type=Path, help='ARM output directory containing SHA256SUMS')
    parser.add_argument('--base', type=Path, help='previous ARM output directory (default searches sibling candidates)')
    parser.add_argument('--ssh-command', default='ssh -o ConnectTimeout=5 -o ServerAliveInterval=10',
                        help='SSH command and options, or a path to an enrolled SSH wrapper')
    parser.add_argument('--launcher', action='store_true', help='also update the two Python launcher scripts from this checkout')
    parser.add_argument('--program-cache', type=Path, help='also update the archive of RG40XX H shader program binaries')
    parser.add_argument('--engine-cache', type=Path, help='also stage the matching compressed engine for RAM-backed launches')
    parser.add_argument('--apply', action='store_true', help='install the changed files (default only checks)')
    args = parser.parse_args()

    candidate = args.candidate.resolve(strict=True)
    files, sources = snapshot(candidate, args.launcher, args.program_cache, args.engine_cache)
    script = Path(__file__).with_name('update_port_remote.py').read_text()
    command = [*shlex.split(args.ssh_command), args.host, shlex.join(['/usr/bin/python3', '-B', '-c', script])]
    check = call(command, {'files': files})
    installed = check['installed']
    print(f'Installed engine SHA-256 {installed[ENGINE]}')
    changed = sorted((name for name, file in files.items() if installed[name] != file['sha256']), key=update_order)
    sd2_bytes = sum(files[name]['size'] for name in changed)
    for name in changed:
        print(f'{name}  {files[name]["size"]:,} bytes')
    if not changed:
        print('The selected files are already current. No SD2 writes.')
        return
    if not args.apply:
        print(f'Would write {sd2_bytes:,} bytes to SD2. Use --apply to update.')
        return

    with tempfile.TemporaryDirectory(prefix='rerac2-update-') as temp:
        payloads, paths = {}, []
        for name in changed:
            source, mode = sources[name], 'raw'
            if name == ENGINE:
                can_compress = check['zstd'] and shutil.which('zstd')
                base = args.base.resolve() / ENGINE if args.base else find_base(candidate, installed[name])
                source, mode = engine_payload(source, installed[name], base, Path(temp), can_compress)
            payloads[name] = {'mode': mode, 'size': source.stat().st_size}
            paths.append(source)
        wire = sum(entry['size'] for entry in payloads.values())
        print(f'Transferring {wire:,} bytes to write {sd2_bytes:,} bytes to SD2.', flush=True)
        result = call(command, {'files': files, 'installed': installed, 'payloads': payloads}, paths)
    if set(result['updated']) != set(changed):
        raise RuntimeError('The installation receipt differs from the selected files.')
    print(f'Verified {len(changed)} updated files on SD2.')


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError, zipfile.BadZipFile) as error:
        raise SystemExit(str(error))
