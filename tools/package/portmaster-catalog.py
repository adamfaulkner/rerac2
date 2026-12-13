#!/usr/bin/env python3
"""Generate the PortMaster feed from a published, checksummed handheld release."""

import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import tempfile
from urllib.request import urlopen
from zipfile import BadZipFile, ZipFile


CATALOG = Path(__file__).resolve().parents[2] / 'ports.json'
RELEASES = 'https://github.com/adamfaulkner/rerac2/releases/download'
PACKAGE = 'rerac2.zip'
METADATA = 'rerac2/port.json'
MANAGED_ITEMS = {'ReRAC2.sh', 'rerac2'}


def catalog_for_release(tag):
    release_url = f'{RELEASES}/{tag}'
    package_url = f'{release_url}/{PACKAGE}'
    with urlopen(f'{release_url}/SHA256SUMS', timeout=30) as response:
        checksum = re.compile(rf'([a-fA-F0-9]{{64}}) [ *]{re.escape(PACKAGE)}')
        hashes = [match[1] for line in response.read().decode('ascii').splitlines()
                  if (match := checksum.fullmatch(line))]
    if len(hashes) != 1:
        raise ValueError(f'SHA256SUMS must contain one checksum for {PACKAGE}')

    with tempfile.TemporaryFile() as package:
        with urlopen(package_url, timeout=30) as response:
            shutil.copyfileobj(response, package)
        size = package.tell()
        package.seek(0)
        if hashlib.file_digest(package, 'sha256').hexdigest() != hashes[0].lower():
            raise ValueError(f'{PACKAGE} failed its published SHA-256 check')
        package.seek(0)
        md5 = hashlib.file_digest(package, lambda: hashlib.md5(usedforsecurity=False)).hexdigest()

        with ZipFile(package) as archive:
            names = archive.namelist()
            if names.count(METADATA) != 1:
                raise ValueError(f'{PACKAGE} must contain one {METADATA}')
            for name in names:
                path = PurePosixPath(name)
                if (not path.parts or path.parts[0] not in MANAGED_ITEMS or
                        '..' in path.parts or '\\' in name):
                    raise ValueError(f'Unexpected install path in {PACKAGE}: {name}')
            port = json.loads(archive.read(METADATA))

    owned = port.get('items') if isinstance(port, dict) else None
    if (not isinstance(owned, list) or any(not isinstance(item, str) for item in owned) or
            port.get('name') != PACKAGE or set(owned) != MANAGED_ITEMS or port.get('items_opt')):
        raise ValueError('The release must keep the existing PortMaster ID and managed paths')
    port['source'] = {'url': package_url, 'size': size, 'md5': md5}
    return json.dumps({'ports': {PACKAGE: port}, 'utils': {}}, indent=2, sort_keys=True) + '\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('tag', help='published tag such as handheld-v0.1.6-r1')
    parser.add_argument('--check', action='store_true', help='verify the checked-in ports.json without writing')
    args = parser.parse_args()
    if not re.fullmatch(r'handheld-v[0-9]+\.[0-9]+\.[0-9]+-r[1-9][0-9]*', args.tag):
        parser.error('expected a handheld-vX.Y.Z-rN release tag')

    try:
        catalog = catalog_for_release(args.tag)
        if args.check:
            if not CATALOG.exists() or CATALOG.read_text(encoding='utf-8') != catalog:
                parser.exit(1, f'{CATALOG.name} does not match {args.tag}\n')
            print(f'{CATALOG.name} matches {args.tag}')
            return
        with tempfile.TemporaryDirectory(dir=CATALOG.parent) as temp:
            staged = Path(temp) / CATALOG.name
            staged.write_text(catalog, encoding='utf-8')
            staged.replace(CATALOG)
        print(f'Updated {CATALOG.name} from {args.tag}')
    except (OSError, ValueError, BadZipFile) as error:
        parser.exit(1, f'Catalog generation failed: {error}\n')


if __name__ == '__main__':
    main()
