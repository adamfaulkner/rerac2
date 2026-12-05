"""Launch ReRAC2 with the first port's scoped Weston/Crusty runtime."""

import contextlib
import ctypes
import fcntl
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile

import client
import foreground
import namespaces
import squashfs
import weston


PORT = Path(__file__).resolve().parents[1]
SD2 = Path('/mnt/sdcard')
PORTMASTER = Path('/mnt/mmc/MUOS/PortMaster')
IMAGE = PORTMASTER / 'libs/weston_pkg_0.2.squashfs'
IMAGE_SHA256 = '0bccaeebc11296bb1fe4278c9677cb82965c5a04bcd63745fa09d78228bc1a93'
MODULE_SHA256 = 'fb5da57e28bd9bf2a5826a1a280dd16a44e614da8aed7f71b310bb819f3b0b5f'
ENGINE = PORT / 'engine/rerac2'
DATA = PORT / 'data'


def validate_data(data):
    receipt = data / 'extract-info.json'
    if not receipt.is_file() or not (data / 'RC2.HDR').is_file():
        raise RuntimeError('Place verified Going Commando extraction in rerac2/data (see README.md).')
    info = json.loads(receipt.read_text())
    if (info.get('game'), info.get('disc'), info.get('data_format')) != ('rac2', 'SCUS_972.68', 1):
        raise RuntimeError('ReRAC2 requires extracted NTSC-U Going Commando v1.01 or v2.00.')


def play(bundle, display, root):
    env = client.environment(
        bundle, display, '/usr/lib/libEGL.so.1', '/usr/lib/libSDL2-2.0.so.0',
        sdl_settings={'SDL_BLITTER_DISABLED': '1', 'SDL_HQ_SCALER': '0', 'SDL_ROTATION': '0'},
        cleanup_library=PORT / 'runtime/compat/libcrusty-cleanup.so',
        platform_profile=client.MUOS_PROFILE,
    )
    env.update(
        RC_WINDOW_SIZE='640x480', RC_FULLSCREEN='1', RC_ASPECT='4:3', RC_RESOLUTION='416',
        RC_MSAA='0', RC_GL_VERTEX_DATA_TEXTURES='1', RC_AUDIO='1', RC_HANDHELD_EXIT_CHORD='1',
        RC_SETTINGS_FILE=str(PORT / 'settings.toml'), RC_SAVE_DIR=str(PORT / 'memcard'),
    )
    with (root / 'game.log').open('xb') as log:
        process = subprocess.Popen([ENGINE, '--data-dir', DATA], env=env, cwd=root / 'tmp',
                                   stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                   start_new_session=True)
        return wait_owned(process)


def wait_owned(process):
    try:
        status = process.wait()
        return status if status >= 0 else 128 - status
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=4)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=2)


def worker(root, device):
    def run(context):
        bundle = root / 'runtime'
        lease = json.loads((root / 'loop-lease.json').read_text())
        squashfs.mount_runtime(device, bundle, context, lease)
        paths = namespaces.setup_paths(root, loader_tmp=True)
        linux = namespaces.Linux()
        linux.mount(DATA, DATA, flags=namespaces.BIND)
        linux.mount(None, DATA, flags=(namespaces.BIND | namespaces.REMOUNT | namespaces.RDONLY
                                       | namespaces.NOSUID | namespaces.NODEV | namespaces.NOEXEC))
        weston.resources(bundle)
        env = weston.environment(bundle, temporary=paths['temporary'], shell='desktop')
        os.chdir(bundle)
        argv = [str(bundle / 'wp_weston'), '--backend=headless', '--renderer=noop', '--shell=desktop-shell.so',
                '--no-config', '--idle-time=0', '--socket=wayland-rerac', '--xwayland', f'--log={root / "weston.log"}']
        return weston.server(argv, env, root, lambda display: play(bundle, display, root), [PORT / 'runtime/seatd.aarch64'])

    return namespaces.run(run)


def supervise(root):
    for name in ('runtime', 'tmp/.X11-unix', 'ipc'):
        (root / name).mkdir(parents=True)
    if ctypes.CDLL(None).prctl(15, b'rerac2-port', 0, 0, 0) != 0:
        raise RuntimeError('Could not set the muOS process name.')

    def interrupted(_signum, _frame):
        raise KeyboardInterrupt

    for signum in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(signum, interrupted)
    with squashfs.LoopLease(IMAGE, IMAGE_SHA256, root, shared_port_runtime=True) as loop:
        with foreground.ForegroundLease(PORTMASTER / 'mod_muOS.txt', MODULE_SHA256, ENGINE, root, ['rerac2-port']):
            parent = os.getpid()

            def parent_death():
                namespaces.Linux().prctl(1, signal.SIGTERM)
                if os.getppid() != parent:
                    os._exit(125)

            with (root / 'worker.log').open('xb') as log:
                process = subprocess.Popen([sys.executable, '-B', __file__, '--worker', root, loop.device],
                                           stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                           start_new_session=True, preexec_fn=parent_death)
                return wait_owned(process)


def main():
    if not PORT.is_relative_to(SD2) or not os.path.ismount(SD2):
        raise RuntimeError('ReRAC2 must be installed on a mounted SD2.')
    owned = (DATA, PORT / 'settings.toml', PORT / 'memcard', PORT / 'play.lock', PORT / 'log.txt', PORT / 'sessions')
    if any(path.is_symlink() for path in owned):
        raise RuntimeError('ReRAC2 data, state and log paths must be regular SD2 paths.')
    with (PORT / 'play.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        with (PORT / 'log.txt').open('w', buffering=1) as log:
            with contextlib.redirect_stdout(log), contextlib.redirect_stderr(log):
                try:
                    validate_data(DATA)
                    sessions = PORT / 'sessions'
                    sessions.mkdir(exist_ok=True)
                    root = Path(tempfile.mkdtemp(prefix='play-', dir=sessions))
                    print(f'Session {root}')
                    status = supervise(root)
                    print(f'Game exit {status}')
                    if status == 0:
                        with (root / 'game.log').open('rb') as game_log:
                            game_log.seek(max(0, os.fstat(game_log.fileno()).st_size - 512 * 1024))
                            print(game_log.read().decode(errors='replace'))
                        shutil.rmtree(root)
                    return status
                except (OSError, ValueError, RuntimeError) as error:
                    print(f'ReRAC2 could not start: {error}')
                    return 1
                except KeyboardInterrupt:
                    print('ReRAC2 was interrupted.')
                    return 130


if __name__ == '__main__':
    if len(sys.argv) == 4 and sys.argv[1] == '--worker':
        sys.exit(worker(Path(sys.argv[2]), sys.argv[3]))
    sys.exit(main())
