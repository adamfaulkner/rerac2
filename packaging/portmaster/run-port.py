"""Launch ReRAC2 with the first port's scoped Weston/Crusty runtime."""

import contextlib
import ctypes
import fcntl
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
import zipfile
import zlib

import benchmark
import client
import foreground
import framebuffer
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
FRAMEBUFFER_LIBRARY = PORT / 'runtime/compat/libfb-pan.so'
PROGRAM_SEED = PORT / 'program-cache.zip'


def validate_data(data):
    receipt = data / 'extract-info.json'
    if not receipt.is_file() or not (data / 'RC2.HDR').is_file():
        raise RuntimeError('Place verified Going Commando extraction in rerac2/data (see README.md).')
    info = json.loads(receipt.read_text())
    if (info.get('game'), info.get('disc'), info.get('data_format')) != ('rac2', 'SCUS_972.68', 1):
        raise RuntimeError('ReRAC2 requires extracted NTSC-U Going Commando v1.01 or v2.00.')


def seed_programs(cache):
    cache.mkdir()
    if not PROGRAM_SEED.is_file():
        return
    try:
        with zipfile.ZipFile(PROGRAM_SEED) as seed:
            entries = seed.infolist()
            names = {entry.filename for entry in entries}
            if (len(names) != len(entries) or sum(entry.file_size for entry in entries) > 24 * 1024 * 1024
                    or any(not re.fullmatch(r'[0-9a-f]{16}\.glbin', entry.filename)
                           or not 24 <= entry.file_size <= 4 * 1024 * 1024 for entry in entries)):
                raise ValueError('Invalid shader program seed inventory')
            for entry in entries:
                with seed.open(entry) as source, (cache / entry.filename).open('xb') as target:
                    shutil.copyfileobj(source, target)
    except (OSError, ValueError, RuntimeError, zipfile.BadZipFile, zlib.error) as error:
        # A bad seed can be rebuilt by the driver in this session's own cache.
        for entry in cache.iterdir():
            entry.unlink()
        print(f'Shader program seed ignored: {error}', file=sys.stderr)


def play(bundle, display, root):
    env = client.environment(
        bundle, display, '/usr/lib/libEGL.so.1', '/usr/lib/libSDL2-2.0.so.0',
        sdl_settings={'SDL_BLITTER_DISABLED': '1', 'SDL_HQ_SCALER': '0', 'SDL_ROTATION': '0'},
        cleanup_library=PORT / 'runtime/compat/libcrusty-cleanup.so',
        platform_profile=client.MUOS_PROFILE,
    )
    env.update(
        MALLOC_MMAP_THRESHOLD_='131072', RC_GFX_PRESET='original', RC_GFX_HUD='high',
        RC_MSAA='0', RC_GL_VERTEX_DATA_TEXTURES='1', RC_AUDIO='1', RC_HANDHELD_EXIT_CHORD='1',
        RC_SHADOWS='0', RC_MOBY_METAL='0', RC_MOBY_GLOW='0',
        RC_FAST_TERRAIN='1', RC_COARSE_TIES='1', RC_FAST_EFFECTS='1', RC_FAST_HUD='1',
        RC_DIRECT_PRESENT='1', RC_DIRECT_VIEW='1', RC_MAIN_SINGLE_THREAD='1', RC_THREADS='1',
        RC_TERRAIN_ATLAS='1', RC_TERRAIN_CPU_SELECTION='1', RC_PROP_BATCHES='1', RC_MOBY_ATLAS='1',
        RC_FAST_SHRUBS='1', RC_SWAY='0', RC_RETAIN_HUD='1', RC_DEFER_PLACED='1',
        RC_REDUCED_DETAIL='1', RC_FAST_ACTORS='1', RC_SHORT_PROPS='1',
        RC_COARSE_ACTOR_FADES='1',
        RC_FAST_WORLD_MIPS='1', RC_FAST_WORLD_COLOUR='1', RC_WORLD_CUTOUTS='1',
        RC_ENDAKO_PROP_DISTANCE='1',
        RC_DORMANT_MESHES='1', RC_SPARSE_RECORDS='1',
        WGPU_GLES_FRAMEBUFFER_REUSE='1', WGPU_GLES_SKIP_EMPTY='1', WGPU_GLES_CPU_STAGING='1',
        RC_SETTINGS_FILE=str(PORT / 'settings.toml'), RC_SAVE_DIR=str(PORT / 'memcard'),
    )
    if os.environ.get('RC_INTERNAL_FB_PACING') == '1':
        env['LD_PRELOAD'] = str(FRAMEBUFFER_LIBRARY) + ':' + env['LD_PRELOAD']
    cache = root / 'program-cache'
    seed_programs(cache)
    env['WGPU_GLES_PROGRAM_CACHE_DIR'] = str(cache)
    case = benchmark.from_environment(os.environ)
    if case is not None:
        env.update(benchmark.environment(*case))
        if os.environ.get('RERAC2_BENCH_TRACE') == '1':
            env.update(RC_FRAME_LOG='1', RC_RENDER_DIAG='1')
    with (root / 'game.log').open('xb') as log:
        process = subprocess.Popen([ENGINE, '--data-dir', DATA], env=env, cwd=root / 'tmp',
                                   stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                   start_new_session=True)
        return wait_owned(process, timeout=(case[1] + 150) if case else None)


def wait_owned(process, timeout=None):
    try:
        status = process.wait(timeout=timeout)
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
        linux = namespaces.Linux()
        candidate = benchmark_candidate()
        if candidate is not None:
            linux.mount(candidate, ENGINE.parent, flags=namespaces.BIND)
            linux.mount(None, ENGINE.parent, flags=(namespaces.BIND | namespaces.REMOUNT
                                                     | namespaces.RDONLY | namespaces.NOSUID | namespaces.NODEV))
        paths = namespaces.setup_paths(root, loader_tmp=True)
        linux.mount(DATA, DATA, flags=namespaces.BIND)
        linux.mount(None, DATA, flags=(namespaces.BIND | namespaces.REMOUNT | namespaces.RDONLY
                                       | namespaces.NOSUID | namespaces.NODEV | namespaces.NOEXEC))
        weston.resources(bundle)
        env = weston.environment(bundle, temporary=paths['temporary'], shell='desktop')
        os.chdir(bundle)
        argv = [str(bundle / 'wp_weston'), '--backend=headless', '--renderer=noop', '--shell=desktop-shell.so',
                '--no-config', '--idle-time=0', '--socket=wayland-rerac', '--xwayland', f'--log={root / "weston.log"}']
        return weston.server(argv, env, root, lambda display: play(bundle, display, root),
                             context, [PORT / 'runtime/seatd.aarch64'])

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
        pacing = framebuffer.four_buffers() if FRAMEBUFFER_LIBRARY.is_file() else contextlib.nullcontext(False)
        with foreground.ForegroundLease(PORTMASTER / 'mod_muOS.txt', MODULE_SHA256, ENGINE, root, ['rerac2-port']), pacing as paced:
            parent = os.getpid()

            def parent_death():
                namespaces.Linux().prctl(1, signal.SIGTERM)
                if os.getppid() != parent:
                    os._exit(125)

            with (root / 'worker.log').open('xb') as log:
                env = dict(os.environ, RC_INTERNAL_FB_PACING='1' if paced else '0')
                process = subprocess.Popen([sys.executable, '-B', __file__, '--worker', root, loop.device],
                                           stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                           start_new_session=True, preexec_fn=parent_death, env=env)
                return wait_owned(process)


def print_log(path, limit):
    if path.is_file():
        with path.open('rb') as log:
            log.seek(max(0, os.fstat(log.fileno()).st_size - limit))
            print(log.read().decode(errors='replace'))


def ram_mount(path):
    with open('/proc/mounts') as mounts:
        return any(fields[1] == str(path) and fields[2] in ('tmpfs', 'devtmpfs')
                   for fields in (line.split() for line in mounts))


def benchmark_candidate():
    if 'RERAC2_BENCH_CASE' not in os.environ or 'RERAC2_BENCH_TREE' not in os.environ:
        return None
    path = Path(os.environ['RERAC2_BENCH_TREE'])
    if (path.parent != Path('/tmp') or not path.name.startswith('rerac2-candidate-')
            or not ram_mount(path.parent) or path.resolve(strict=True) != path):
        raise ValueError('Expected an owned ReRAC2 candidate directory on RAM-backed /tmp.')
    meta = path.stat()
    if meta.st_uid != os.geteuid() or not stat.S_ISDIR(meta.st_mode) or meta.st_mode & 0o077:
        raise ValueError('The RAM candidate directory must be private and owned by the launcher.')
    engine, shaders = path / 'rerac2', path / 'assets/shaders'
    if (engine.resolve(strict=True) != engine or not engine.is_file() or not os.access(engine, os.X_OK)
            or shaders.resolve(strict=True) != shaders or not shaders.is_dir()):
        raise ValueError('The RAM candidate must contain a ReRAC2 executable and shaders.')
    return path


def run_benchmark(case):
    # The private Weston namespace replaces /tmp, /run and /dev/shm.
    # A sibling to /dev/shm stays accessible to the worker and supervisor.
    ram = Path('/dev')
    if not ram_mount(ram):
        raise RuntimeError('The benchmark requires a RAM-backed /dev mount.')
    with tempfile.TemporaryDirectory(prefix='rerac2-bench-', dir=ram) as session:
        root = Path(session)
        print(f'Benchmark {case[0]}, {case[1]} seconds, audio {case[2]}', flush=True)
        status = None
        try:
            status = supervise(root)
            print(f'Game exit {status}')
            return status
        finally:
            print_log(root / 'game.log', 2 * 1024 * 1024)
            print_log(root / 'worker.log', 64 * 1024)
            if status != 0:
                print_log(root / 'weston.log', 64 * 1024)
                print_log(root / 'foreground-helper.log', 16 * 1024)


@contextlib.contextmanager
def play_lock():
    fd = os.open(PORT, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield
    finally:
        os.close(fd)


def main():
    if not PORT.is_relative_to(SD2) or not os.path.ismount(SD2):
        raise RuntimeError('ReRAC2 must be installed on a mounted SD2.')
    owned = (DATA, PORT / 'settings.toml', PORT / 'memcard', PORT / 'log.txt', PROGRAM_SEED, FRAMEBUFFER_LIBRARY)
    if any(path.is_symlink() for path in owned):
        raise RuntimeError('ReRAC2 data, state and log paths must be regular SD2 paths.')
    with play_lock():
        try:
            case = benchmark.from_environment(os.environ)
            if case is not None:
                validate_data(DATA)
                benchmark_candidate()
                return run_benchmark(case)
        except (OSError, ValueError, RuntimeError) as error:
            print(f'ReRAC2 benchmark could not start: {error}', file=sys.stderr)
            return 1
        except KeyboardInterrupt:
            print('ReRAC2 benchmark was interrupted.', file=sys.stderr)
            return 130
        ram = Path('/dev')
        if not ram_mount(ram):
            raise RuntimeError('ReRAC2 requires a RAM-backed /dev mount for session files.')
        with tempfile.TemporaryDirectory(prefix='rerac2-play-', dir=ram) as session:
            root = Path(session)
            try:
                validate_data(DATA)
                status = supervise(root)
                message = f'Game exit {status}'
            except (OSError, ValueError, RuntimeError) as error:
                status, message = 1, f'ReRAC2 could not start: {error}'
            except KeyboardInterrupt:
                return 130
            if status != 0:
                with (PORT / 'log.txt').open('w') as log, contextlib.redirect_stdout(log):
                    print(message)
                    print_log(root / 'game.log', 128 * 1024)
                    print_log(root / 'worker.log', 32 * 1024)
                    print_log(root / 'weston.log', 32 * 1024)
            return status


if __name__ == '__main__':
    if len(sys.argv) == 4 and sys.argv[1] == '--worker':
        sys.exit(worker(Path(sys.argv[2]), sys.argv[3]))
    sys.exit(main())
