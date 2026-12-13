"""Prepare player-owned data using the packaged ReRAC2 extractor."""

import ctypes
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time


DATA_BYTES = 3_807_638_923
HEADROOM = 128 * 1024 * 1024
STAGES = {'identify': 'Checking disc', 'copy': 'Copying game files', 'verify': 'Verifying game files'}
ERRORS = {
    10: 'The disc image could not be read. Copy your ISO to the SD card again.',
    11: 'Use a plain PS2 ISO. Compressed images and raw BIN files are unsupported.',
    20: 'This image is not a supported Going Commando disc.',
    21: 'Use the North American Going Commando PS2 disc, revision 2.00.',
    30: 'Could not write game files. Check that the Ports card is writable and has free space.',
    31: 'The Ports card ran out of space. Free more space and launch ReRAC2 again.',
    40: 'The game files failed verification. Copy or dump your disc again and retry.',
}


def exists(path):
    return path.exists() or path.is_symlink()


def require_kind(path, kind):
    if path.is_symlink() or not getattr(path, kind)():
        raise RuntimeError(f'Expected {path.name} to be a regular player file or folder.')


def verify_package(port, state, files, notify=None):
    cache = state / '.verified-package.json'
    if not isinstance(files, dict) or not {'engine/rerac2', 'engine/rerac2-extract',
                                           'runtime/disc_setup.py', 'runtime/run-port.py'} <= files.keys():
        raise RuntimeError('Incomplete package manifest. Reinstall rerac2.zip in PortMaster.')
    identity = hashlib.sha256(json.dumps(files, sort_keys=True).encode()).hexdigest()
    checked = {}
    for name, entry in files.items():
        path = port / name
        try:
            if not path.resolve().is_relative_to(port):
                raise ValueError(name)
            require_kind(path, 'is_file')
            meta = path.stat()
            if meta.st_size != entry['size']:
                raise ValueError(name)
        except (OSError, RuntimeError, KeyError, ValueError, TypeError) as exc:
            raise RuntimeError('ReRAC2 files are incomplete. Reinstall rerac2.zip in PortMaster.') from exc
        checked[name] = [meta.st_ino, meta.st_size, meta.st_mtime_ns, meta.st_ctime_ns]
    receipt = {'manifest': identity, 'inventory': checked}
    try:
        if cache.is_file() and not cache.is_symlink() and json.loads(cache.read_text()) == receipt:
            return
    except (ValueError, OSError):
        pass
    if notify is not None:
        notify('Checking the ReRAC2 installation')
    for name, entry in files.items():
        path = port / name
        with path.open('rb') as stream:
            if hashlib.file_digest(stream, 'sha256').hexdigest() != entry['sha256']:
                raise RuntimeError('ReRAC2 files are damaged. Reinstall rerac2.zip in PortMaster.')
    with tempfile.TemporaryDirectory(prefix='.verify-package-', dir=state) as temp:
        staged = Path(temp) / 'receipt'
        staged.write_text(json.dumps(receipt) + '\n')
        staged.replace(cache)


def validate_data(data):
    require_kind(data, 'is_dir')
    receipt = data / 'extract-info.json'
    require_kind(receipt, 'is_file')
    for name in ('RC2.HDR', 'SCUS_972.68', 'SYSTEM.CNF'):
        require_kind(data / name, 'is_file')
    require_kind(data / 'G', 'is_dir')
    for name in ('G/MISC.WAD', 'G/LEVEL0.WAD'):
        require_kind(data / name, 'is_file')
    info = json.loads(receipt.read_text())
    if not isinstance(info, dict) or (info.get('game'), info.get('disc'), info.get('data_format')) != (
            'rac2', 'SCUS_972.68', 1):
        raise RuntimeError('The installed Going Commando data has an incompatible format.')


def run_extractor(extractor, args, notify, lock_fd):
    env = os.environ.copy()
    env.pop('RC_ISO', None)
    env.pop('LD_PRELOAD', None)
    env.pop('LD_LIBRARY_PATH', None)
    disc, terminal, shown = None, None, None
    shown_at, shown_percent = 0, None
    with subprocess.Popen([extractor, *args, '--json'], env=env, pass_fds=(lock_fd,),
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL) as child:
        try:
            while line := child.stdout.readline(8193):
                if len(line) > 8192:
                    raise RuntimeError('The extractor returned an invalid status. Reinstall the ZIP.')
                event = json.loads(line)
                if terminal is not None or not isinstance(event, dict):
                    raise RuntimeError('The extractor returned an invalid status. Reinstall the ZIP.')
                match event.get('type'):
                    case 'disc':
                        disc = event
                    case 'done' | 'error':
                        terminal = event
                    case 'progress':
                        stage = event.get('stage')
                        done, total = event.get('done'), event.get('total')
                        if (stage not in STAGES or type(done) is not int or type(total) is not int
                                or not 0 <= done <= total):
                            raise RuntimeError('The extractor returned invalid progress. Reinstall the ZIP.')
                        percent = 100 * done // total if total else 0
                        now = time.monotonic()
                        if stage == 'identify' and args[0] == 'extract':
                            continue
                        if (stage != shown or (percent != shown_percent
                                               and (now - shown_at >= 3 or done == total))):
                            notify(f'{STAGES[stage]}: {percent}%\nKeep the handheld on.')
                            shown, shown_at, shown_percent = stage, now, percent
            status = child.wait()
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()
    if status or not terminal or terminal.get('type') != 'done':
        if terminal and terminal.get('type') == 'error':
            status = terminal.get('code', status)
            if status == 31 and isinstance(terminal.get('message'), str):
                print(terminal['message'], flush=True)
        raise RuntimeError(ERRORS.get(status if type(status) is int else None, f'The extractor could not finish (code {status}). Reinstall the ZIP and retry.'))
    return disc


def flush_card(root):
    # Linux syncfs also covers FAT/exFAT mounts and reports writeback errors.
    libc = ctypes.CDLL(None, use_errno=True)
    fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        if libc.syncfs(fd) != 0:
            code = ctypes.get_errno()
            raise OSError(code, os.strerror(code))
    finally:
        os.close(fd)


def stage_dir(state):
    staging = state / '.rerac2-setup'
    marker = staging / '.owned-by-rerac2'
    if exists(staging):
        require_kind(staging, 'is_dir')
        if exists(marker):
            require_kind(marker, 'is_file')
            if marker.stat().st_size != 0:
                raise RuntimeError('Move the existing .rerac2-setup folder out of rerac2-user and retry.')
            shutil.rmtree(staging)
        else:
            # An interruption between mkdir and marker creation leaves an empty directory.
            # rmdir refuses to remove unknown data.
            staging.rmdir()
    staging.mkdir(mode=0o700)
    marker.touch(exist_ok=False)
    return staging


def check_tree(path):
    for parent, dirs, files in os.walk(path):
        for name in dirs:
            require_kind(Path(parent) / name, 'is_dir')
        for name in files:
            require_kind(Path(parent) / name, 'is_file')


def migrate_player_files(port, state, notify):
    for name, kind in (('memcard', 'is_dir'), ('settings.toml', 'is_file')):
        source, dest = port / name, state / name
        if exists(dest):
            require_kind(dest, kind)
        elif exists(source):
            require_kind(source, kind)
            notify('Copying existing saves and settings')
            with tempfile.TemporaryDirectory(prefix='.import-', dir=state) as temp:
                copy = Path(temp) / name
                if source.is_dir():
                    check_tree(source)
                    shutil.copytree(source, copy)
                else:
                    shutil.copyfile(source, copy)
                flush_card(state)
                copy.rename(dest)
                flush_card(state)


def select_iso(inbox):
    matches = sorted(path for path in inbox.iterdir() if path.suffix.lower() == '.iso')
    if len(matches) != 1:
        action = 'Copy your ISO to' if not matches else 'Leave only one ISO in'
        raise RuntimeError(f'{action} ports/rerac2-user/disc/ on the Ports card, then launch ReRAC2 again.')
    require_kind(matches[0], 'is_file')
    return matches[0]


def prepare_data(port, state, notify, lock_fd):
    data, previous, inbox = (state / name for name in ('data', 'previous-data', 'disc'))
    extractor = port / 'engine/rerac2-extract'
    migrate_player_files(port, state, notify)
    inbox.mkdir(exist_ok=True)
    require_kind(inbox, 'is_dir')
    if not exists(data) and exists(previous):
        require_kind(previous, 'is_dir')
        previous.rename(data)
        flush_card(state)
    if exists(data):
        require_kind(data, 'is_dir')
        try:
            validate_data(data)
        except (ValueError, OSError, RuntimeError):
            if exists(previous):
                raise RuntimeError('Move previous-data out of rerac2-user before rebuilding the installation.')
        else:
            return data

    legacy = port / 'data'
    import_legacy = not exists(data) and exists(legacy) and not any(
        path.suffix.lower() == '.iso' for path in inbox.iterdir())
    if import_legacy:
        try:
            validate_data(legacy)
            check_tree(legacy)
        except (OSError, ValueError, RuntimeError) as error:
            raise RuntimeError('The old game data is incomplete. Copy your ISO to ports/rerac2-user/disc/ on the Ports card and retry.') from error
    else:
        iso = select_iso(inbox)
        notify('Checking disc')
        disc = run_extractor(extractor, ['identify', '--iso', iso], notify, lock_fd)
        if not disc or not disc.get('supported') or disc.get('version') != '2.00':
            raise RuntimeError(ERRORS[21])
    staging = stage_dir(state)
    try:
        planned = sum(path.stat().st_size for path in legacy.rglob('*') if path.is_file()) if import_legacy else DATA_BYTES
        free = shutil.disk_usage(state).free
        if free < planned + HEADROOM:
            raise RuntimeError(f'Free at least {(planned + HEADROOM - free + 2**20 - 1) // 2**20} MiB more on the Ports card and retry.')
        pending = staging / 'data'
        if import_legacy:
            notify('Copying existing game data\nKeep the handheld on.')
            shutil.copytree(legacy, pending)
        else:
            run_extractor(extractor, ['extract', '--iso', iso, '--out', pending], notify, lock_fd)
        flush_card(state)
        try:
            run_extractor(extractor, ['verify', '--out', pending], notify, lock_fd)
            validate_data(pending)
        except (OSError, ValueError, RuntimeError) as error:
            if not import_legacy:
                raise
            raise RuntimeError('The old game data failed verification. Copy your ISO to ports/rerac2-user/disc/ on the Ports card and retry.') from error
        if exists(data):
            data.rename(previous)
            flush_card(state)
        pending.rename(data)
        flush_card(state)
    finally:
        shutil.rmtree(staging)
    notify('Starting ReRAC2')
    return data
