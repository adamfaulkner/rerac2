"""Receive ReRAC2 engine and shader updates on muOS over SSH."""

import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile


SD2 = Path('/mnt/sdcard')
PORT = SD2 / 'ports/rerac2'
RAM = Path('/dev')
ENGINE = 'rerac2'
ENGINE_CACHE = 'engine-cache.zip'
SHADER = re.compile(r'assets/shaders/[a-zA-Z0-9_.-]+\.wgsl')
LAUNCHER = ('runtime/run-port.py', 'runtime/benchmark.py')
PROGRAM_CACHE = 'program-cache.zip'


def sha256(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def validate_install():
    if not SD2.is_mount() or os.statvfs(SD2).f_flag & os.ST_RDONLY:
        raise RuntimeError('Mount SD2 read/write before updating ReRAC2.')
    if PORT.resolve(strict=True) != PORT:
        raise RuntimeError('Expected a regular ReRAC2 installation on SD2.')
    metadata = PORT / 'port.json'
    if metadata.is_symlink() or json.loads(metadata.read_text()).get('name') != 'rerac2.zip':
        raise RuntimeError('Install the ReRAC2 PortMaster port first.')
    build_info = PORT / 'build.json'
    if build_info.is_file() and json.loads(build_info.read_text()).get('state_layout') == 1:
        raise RuntimeError('Update this ReRAC2 installation by reinstalling its ZIP in PortMaster.')


def installed_path(name):
    if name in LAUNCHER or name in (PROGRAM_CACHE, ENGINE_CACHE):
        return PORT / name
    if name == ENGINE or SHADER.fullmatch(name):
        return PORT / 'engine' / name
    raise ValueError(f'Unexpected package path {name!r}')


def update_order(name):
    return (name == ENGINE, name)


def inventory(files):
    if ENGINE not in files:
        raise ValueError('Expected the engine in the candidate manifest.')
    installed = {}
    for name in files:
        path = installed_path(name)
        if path.parent.resolve(strict=True) != path.parent or path.is_symlink():
            raise ValueError(f'Unexpected symlink at {path}')
        if not path.exists() and name != ENGINE:
            installed[name] = None
        elif path.is_file():
            installed[name] = sha256(path)
        else:
            raise ValueError(f'Expected a regular installed file at {path}')
    return installed


def receive(stream, size, target):
    with target.open('xb') as output:
        while size:
            data = stream.read(min(size, 1024 * 1024))
            if not data:
                raise ValueError('Update transfer ended early.')
            output.write(data)
            size -= len(data)


def replace(source, target, executable):
    with tempfile.NamedTemporaryFile(prefix='.rerac2-update-', dir=target.parent, delete=False) as output:
        temp = Path(output.name)
        try:
            with source.open('rb') as stream:
                shutil.copyfileobj(stream, output, length=1024 * 1024)
            # FAT sets the mode at mount time. On other filesystems the
            # executable bit needs to be set on the replacement explicitly.
            if executable and not stat.S_IMODE(os.fstat(output.fileno()).st_mode) & 0o111:
                os.fchmod(output.fileno(), 0o755)
            output.flush()
            os.fsync(output.fileno())
            output.close()
            temp.replace(target)
        finally:
            temp.unlink(missing_ok=True)


def apply(files, expected, payloads, stream):
    installed = inventory(files)
    changed = {name for name, entry in files.items() if entry['sha256'] != installed[name]}
    if installed != expected or changed != payloads.keys():
        raise RuntimeError('Installed files changed since the check. Run the update again.')
    if not changed:
        return
    mounts = (line.split() for line in Path('/proc/mounts').read_text().splitlines())
    if not any(row[1] == str(RAM) and row[2] in ('tmpfs', 'devtmpfs') for row in mounts):
        raise RuntimeError('The update requires RAM-backed staging.')
    with tempfile.TemporaryDirectory(prefix='rerac2-update-', dir=RAM) as temp:
        scratch = Path(temp)
        staged = []
        # Switch the engine after its shaders. Stage and check every byte
        # before writing to SD2.
        for i, name in enumerate(sorted(changed, key=update_order)):
            target = installed_path(name)
            entry = files[name]
            payload = payloads[name]
            mode, wire_size = payload['mode'], payload['size']
            if mode not in ('raw', 'zstd', 'patch') or not 0 < wire_size <= entry['size']:
                raise ValueError(f'Invalid payload for {name}')
            incoming = scratch / f'incoming-{i}'
            receive(stream, wire_size, incoming)
            backup = scratch / f'old-{i}' if installed[name] is not None else None
            if backup is not None:
                shutil.copyfile(target, backup)
            ready = incoming
            if mode != 'raw':
                args = ['zstd', '-q', '-d', '-M256MB']
                if mode == 'patch':
                    if backup is None:
                        raise ValueError(f'Missing patch base for {name}')
                    args += [f'--patch-from={backup}', '--mmap-dict']
                ready = scratch / f'ready-{i}'
                subprocess.run([*args, str(incoming), '-o', str(ready)], check=True, timeout=120)
                incoming.unlink()
            if ready.stat().st_size != entry['size'] or sha256(ready) != entry['sha256']:
                raise ValueError(f'Candidate checksum mismatch for {name}')
            staged.append((name, target, ready, backup))
        if stream.read(1):
            raise ValueError('Unexpected bytes after the update.')

        attempted = []
        refreshes_engine = any(name == ENGINE or SHADER.fullmatch(name) for name in changed)
        try:
            for name, target, ready, backup in staged:
                attempted.append((name, target, backup))
                replace(ready, target, name == ENGINE)
                if sha256(target) != files[name]['sha256']:
                    raise OSError(f'Installed checksum mismatch for {name}')
            if refreshes_engine and ENGINE_CACHE not in files:
                cache = installed_path(ENGINE_CACHE)
                if cache.is_file() and not cache.is_symlink():
                    cache.unlink()
        except BaseException:
            for name, target, backup in reversed(attempted):
                if backup is None:
                    target.unlink(missing_ok=True)
                elif not target.is_file() or sha256(target) != installed[name]:
                    replace(backup, target, name == ENGINE)
            raise


def main():
    def interrupted(_number, _frame):
        raise KeyboardInterrupt

    for number in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(number, interrupted)
    validate_install()
    stream = sys.stdin.buffer
    request = json.loads(stream.readline())
    files = request['files']
    fd = os.open(PORT, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise RuntimeError('Close ReRAC2 before updating it.') from None
        if 'payloads' in request:
            apply(files, request['installed'], request['payloads'], stream)
            print(json.dumps({'updated': sorted(request['payloads'])}))
        else:
            print(json.dumps({'installed': inventory(files), 'zstd': bool(shutil.which('zstd'))}))
    finally:
        os.close(fd)


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error))
    except KeyboardInterrupt:
        raise SystemExit('ReRAC2 update interrupted.')
