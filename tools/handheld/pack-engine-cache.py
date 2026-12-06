#!/usr/bin/env python3
"""Pack a verified RG40XX H build for the launcher's RAM-backed engine cache."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

from update_port_remote import ENGINE, SHADER, sha256


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('candidate', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--squashfs-only', action='store_true', help='write a standalone image for a staged device run')
    args = parser.parse_args()
    candidate = args.candidate.resolve(strict=True)
    expected = {}
    for line in (candidate / 'SHA256SUMS').read_text().splitlines():
        digest, name = line.split('  ', 1)
        if name == ENGINE or SHADER.fullmatch(name):
            expected[name] = digest
    binary = candidate / ENGINE
    shaders = candidate / 'assets/shaders'
    if set(expected) != {ENGINE, *(path.relative_to(candidate).as_posix() for path in shaders.glob('*.wgsl'))}:
        raise ValueError('Engine cache requires a complete shader inventory.')
    if not shaders.is_dir() or len(expected) < 2:
        raise ValueError('Engine cache requires an executable and shaders.')
    for name, digest in expected.items():
        path = candidate / name
        if path.resolve(strict=True) != path or not path.is_file() or sha256(path) != digest:
            raise ValueError(f'File differs from the frozen candidate: {name}')
    with binary.open('rb') as stream:
        header = hashlib.sha256(stream.read(64 * 1024)).hexdigest()
    manifest = {'engine_header': header, 'engine_size': binary.stat().st_size,
                'shaders': {Path(name).name: digest for name, digest in expected.items() if name != ENGINE}}

    with tempfile.TemporaryDirectory(prefix='rerac2-engine-cache-', dir=args.output.parent) as scratch:
        image = Path(scratch) / 'engine.squashfs'
        subprocess.run(['mksquashfs', str(binary), str(candidate / 'assets'), str(image),
                        '-noappend', '-no-progress', '-quiet', '-no-xattrs', '-all-root', '-root-mode', '0700',
                        '-comp', 'gzip', '-processors', '2'], check=True)
        if args.squashfs_only:
            os.link(image, args.output)
        else:
            with zipfile.ZipFile(args.output, 'x') as archive:
                archive.write(image, image.name)
                archive.writestr('manifest.json', json.dumps(manifest, sort_keys=True))


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error))
