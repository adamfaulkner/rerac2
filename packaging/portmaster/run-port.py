"""Launch ReRAC2 with the first port's scoped Weston/Crusty runtime."""

import contextlib
import ctypes
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import select
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time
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
CARDS = (Path('/mnt/mmc'), Path('/mnt/sdcard'))
PORTMASTER = Path('/mnt/mmc/MUOS/PortMaster')
IMAGE = PORTMASTER / 'libs/weston_pkg_0.2.squashfs'
IMAGE_SHA256 = '0bccaeebc11296bb1fe4278c9677cb82965c5a04bcd63745fa09d78228bc1a93'
MODULE_SHA256 = 'fb5da57e28bd9bf2a5826a1a280dd16a44e614da8aed7f71b310bb819f3b0b5f'
ENGINE = PORT / 'engine/rerac2'
ENGINE_CACHE = PORT / 'engine-cache.zip'
PLAYER = PORT.with_name('rerac2-user')
FRAMEBUFFER_LIBRARY = PORT / 'runtime/compat/libfb-pan.so'
PROGRAM_SEED = PORT / 'program-cache.zip'
MUOS_MESSAGE = Path('/opt/muos/frontend/muxmessage')
# Andromeda presents the RG35XX H and RG40XX H pads in the same Linux gamepad order.
ANDROMEDA_CONTROLS = (
    'a:b1,b:b0,x:b3,y:b2,leftshoulder:b4,rightshoulder:b5,'
    'lefttrigger:b6,righttrigger:b7,guide:b10,start:b9,back:b8,'
    'dpup:h0.1,dpleft:h0.8,dpright:h0.2,dpdown:h0.4,'
    'leftx:a0,lefty:a1,leftstick:b11,rightx:a2,righty:a3,rightstick:b12,platform:Linux,'
)
ANDROMEDA_GUIDS = ('060000006d750000060700006f730000', '060000006d7500000a0700006f730000')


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


def stage_engine_cache(root, stack):
    if not ENGINE_CACHE.is_file() or benchmark_candidate() is not None:
        return
    owned = root / 'engine-cache'
    try:
        with zipfile.ZipFile(ENGINE_CACHE) as cache:
            entries = cache.infolist()
            if len(entries) != 2 or {entry.filename for entry in entries} != {'engine.squashfs', 'manifest.json'}:
                raise ValueError('Invalid engine cache inventory')
            image = cache.getinfo('engine.squashfs')
            if not 4 <= image.file_size <= 96 * 1024 * 1024 or image.compress_type != zipfile.ZIP_STORED:
                raise ValueError('Invalid engine cache image')
            if cache.getinfo('manifest.json').file_size > 16 * 1024:
                raise ValueError('Invalid engine cache manifest')
            manifest = json.loads(cache.read('manifest.json'))
            # The header contains the linker's build ID. Read the small shader
            # set in full so a loose update cannot launch an older image.
            with ENGINE.open('rb') as binary:
                header = hashlib.sha256(binary.read(64 * 1024)).hexdigest()
            shaders = {path.name: hashlib.sha256(path.read_bytes()).hexdigest()
                       for path in (ENGINE.parent / 'assets/shaders').glob('*.wgsl')}
            if manifest != {'engine_header': header, 'engine_size': ENGINE.stat().st_size, 'shaders': shaders}:
                raise ValueError('Engine cache does not match the installed executable and shaders')

            owned.mkdir()
            packed = owned / 'engine.squashfs'
            with cache.open(image) as source, packed.open('xb') as target:
                shutil.copyfileobj(source, target, length=1024 * 1024)
            (owned / 'mounted').mkdir()
        # Reading the archive checked the CRC. The loop lease keeps the RAM
        # image read-only and releases its own device when the worker exits.
        stack.enter_context(squashfs.LoopLease(packed, None, owned, verify_content=False))
    except (OSError, ValueError, RuntimeError, zipfile.BadZipFile, zlib.error) as error:
        if owned.is_dir():
            shutil.rmtree(owned)
        print(f'Engine cache ignored: {error}', file=sys.stderr)


def play(bundle, display, root, data, state):
    env = client.environment(
        bundle, display, '/usr/lib/libEGL.so.1', '/usr/lib/libSDL2-2.0.so.0',
        sdl_settings={'SDL_BLITTER_DISABLED': '1', 'SDL_HQ_SCALER': '0', 'SDL_ROTATION': '0'},
        cleanup_library=PORT / 'runtime/compat/libcrusty-cleanup.so',
        platform_profile=client.MUOS_PROFILE,
    )
    env['SDL_GAMECONTROLLERCONFIG'] = '\n'.join((
        env['SDL_GAMECONTROLLERCONFIG'],
        *(f'{guid},muOS-Keys,{ANDROMEDA_CONTROLS}' for guid in ANDROMEDA_GUIDS),
    ))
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
        RC_SETTINGS_FILE=str(state / 'settings.toml'), RC_SAVE_DIR=str(state / 'memcard'),
    )
    if os.environ.get('RC_INTERNAL_FB_PACING') == '1':
        env['LD_PRELOAD'] = str(FRAMEBUFFER_LIBRARY) + ':' + env['LD_PRELOAD']
    cache = root / 'program-cache'
    if state == PORT:
        seed_programs(cache)
    else:
        cache.mkdir()
    env['WGPU_GLES_PROGRAM_CACHE_DIR'] = str(cache)
    case = benchmark.from_environment(os.environ)
    if case is not None:
        env.update(benchmark.environment(*case))
        if os.environ.get('RERAC2_BENCH_TRACE') == '1':
            env.update(RC_FRAME_LOG='1', RC_RENDER_DIAG='1')
    with (root / 'game.log').open('xb') as log:
        process = subprocess.Popen([ENGINE, '--data-dir', data], env=env, cwd=root / 'tmp',
                                   stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                   start_new_session=True)
        status = wait_owned(process, timeout=(case[1] + 150) if case else None)
        print(f'ReRAC2 engine exit {status}', flush=True)
        return status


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


def worker(root, device, data, state):
    def run(context):
        bundle = root / 'runtime'
        lease = json.loads((root / 'loop-lease.json').read_text())
        squashfs.mount_runtime(device, bundle, context, lease)
        linux = namespaces.Linux()
        candidate = benchmark_candidate()
        cached = root / 'engine-cache'
        cached_lease = cached / 'loop-lease.json'
        if cached_lease.is_file():
            engine_lease = json.loads(cached_lease.read_text())
            candidate = cached / 'mounted'
            squashfs.mount_runtime(engine_lease['device'], candidate, context, engine_lease)
        if candidate is not None:
            linux.mount(candidate, ENGINE.parent, flags=namespaces.BIND)
            linux.mount(None, ENGINE.parent, flags=(namespaces.BIND | namespaces.REMOUNT
                                                     | namespaces.RDONLY | namespaces.NOSUID | namespaces.NODEV))
        paths = namespaces.setup_paths(root, loader_tmp=True)
        linux.mount(data, data, flags=namespaces.BIND)
        linux.mount(None, data, flags=(namespaces.BIND | namespaces.REMOUNT | namespaces.RDONLY
                                       | namespaces.NOSUID | namespaces.NODEV | namespaces.NOEXEC))
        weston.resources(bundle)
        env = weston.environment(bundle, temporary=paths['temporary'], shell='desktop')
        os.chdir(bundle)
        argv = [str(bundle / 'wp_weston'), '--backend=headless', '--renderer=noop', '--shell=desktop-shell.so',
                '--no-config', '--idle-time=0', '--socket=wayland-rerac', '--xwayland', f'--log={root / "weston.log"}']
        return weston.server(argv, env, root, lambda display: play(bundle, display, root, data, state),
                             context, [PORT / 'runtime/seatd.aarch64'])

    return namespaces.run(run)


@contextlib.contextmanager
def prefer_native_gpu_frequency():
    gpu = Path('/sys/class/devfreq/gpu')
    minimum = gpu / 'min_freq'
    preferred = 600_000_000
    limit = 80_000
    try:
        before = int(minimum.read_text())
        maximum = int((gpu / 'max_freq').read_text())
        available = (gpu / 'available_frequencies').read_text().split()
        zones = {zone.joinpath('type').read_text().strip(): zone / 'temp'
                 for zone in Path('/sys/class/thermal').glob('thermal_zone*')}
        sensors = (zones['cpu_thermal_zone'], zones['gpu_thermal_zone'])
        enabled = (before < preferred and (not maximum or maximum >= preferred) and str(preferred) in available
                   and max(int(path.read_text()) for path in sensors) < limit)
    except (KeyError, OSError, ValueError):
        enabled = False
    if not enabled:
        yield
        return
    try:
        reader, writer = os.pipe2(os.O_CLOEXEC)
    except OSError:
        yield
        return

    try:
        watchdog = os.fork()
    except OSError:
        os.close(reader)
        os.close(writer)
        yield
        return
    if watchdog == 0:
        os.close(writer)
        try:
            os.setsid()
            while not select.select([reader], [], [], 2)[0]:
                if max(int(path.read_text()) for path in sensors) >= limit:
                    print('Stock GPU frequency preference released at 80°C', flush=True)
                    break
        finally:
            released = False
            try:
                if int(minimum.read_text()) == preferred:
                    minimum.write_text(f'{before}\n')
                released = int(minimum.read_text()) != preferred
            finally:
                os._exit(0 if released else 1)
    os.close(reader)
    try:
        try:
            minimum.write_text(f'{preferred}\n')
            if int(minimum.read_text()) == preferred:
                print('Stock GPU frequency preference active at 600 MHz', flush=True)
        except OSError as error:
            print(f'GPU frequency preference unavailable: {error}', file=sys.stderr)
        yield
    finally:
        os.close(writer)
        if os.waitstatus_to_exitcode(os.waitpid(watchdog, 0)[1]) != 0:
            print('GPU frequency preference could not be restored', file=sys.stderr)


def supervise(root, data, state):
    for name in ('runtime', 'tmp/.X11-unix', 'ipc'):
        (root / name).mkdir(parents=True)
    def interrupted(_signum, _frame):
        raise KeyboardInterrupt

    for signum in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(signum, interrupted)
    with contextlib.ExitStack() as stack:
        stack.enter_context(prefer_native_gpu_frequency())
        if state == PORT:
            stage_engine_cache(root, stack)
        loop = stack.enter_context(squashfs.LoopLease(IMAGE, IMAGE_SHA256, root, shared_port_runtime=True))
        pacing = framebuffer.four_buffers() if FRAMEBUFFER_LIBRARY.is_file() else contextlib.nullcontext(False)
        with foreground.ForegroundLease(PORTMASTER / 'mod_muOS.txt', MODULE_SHA256, ENGINE, root, ['rerac2-port']), pacing as paced:
            parent = os.getpid()

            def parent_death():
                namespaces.Linux().prctl(1, signal.SIGTERM)
                if os.getppid() != parent:
                    os._exit(125)

            with (root / 'worker.log').open('xb') as log:
                env = dict(os.environ, RC_INTERNAL_FB_PACING='1' if paced else '0')
                process = subprocess.Popen([sys.executable, '-B', __file__, '--worker', root, loop.device, data, state],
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


def run_benchmark(case, data, state):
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
            status = supervise(root, data, state)
            print(f'Game exit {status}')
            return status
        finally:
            print_log(root / 'game.log', 2 * 1024 * 1024)
            print_log(root / 'worker.log', 64 * 1024)
            if status != 0:
                print_log(root / 'weston.log', 64 * 1024)
                print_log(root / 'foreground-helper.log', 16 * 1024)


@contextlib.contextmanager
def play_lock(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as exc:
            raise RuntimeError('ReRAC2 is already running, being installed, or updating.') from exc
        yield fd
    finally:
        os.close(fd)


class SetupMessage:
    def __init__(self):
        self.process = None
        self.directory = None

    def close(self):
        if self.directory is not None:
            self.directory.cleanup()
            self.directory = None
        if self.process is not None:
            if self.process.poll() is None:
                try:
                    self.process.wait(timeout=1)
                except subprocess.TimeoutExpired:
                    self.stop()
            self.process = None

    def stop(self):
        self.process.terminate()
        try:
            self.process.wait(timeout=2)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()

    def show(self, message, *, error=False):
        print(message, flush=True)
        try:
            if os.access(MUOS_MESSAGE, os.X_OK):
                self.show_muos(message)
                if error:
                    time.sleep(12)
            else:
                self.close()
                args = [PORTMASTER / 'portmsg.aarch64', '--title', 'ReRAC2', '--text', message]
                if not error:
                    args += ['--wait', '--type', 'info']
                self.start(args)
                if error:
                    try:
                        self.process.wait(timeout=15)
                    except subprocess.TimeoutExpired:
                        self.close()
        except OSError as exc:
            print(f'Could not display ReRAC2 status: {exc}', file=sys.stderr)
            self.close()

    def show_muos(self, message):
        # muxmessage detaches from its original process. The live file owns
        # the display's lifetime, including across progress updates.
        start = self.directory is None
        if start:
            self.close()
            self.directory = tempfile.TemporaryDirectory(prefix='rerac2-message-', dir='/tmp')
        live = Path(self.directory.name) / 'status'
        update = live.with_name('next')
        rendered = ('ReRAC2\n\n' + message).replace('\n', r'\n')
        update.write_text(rendered + '\n')
        update.replace(live)
        if start:
            self.start([MUOS_MESSAGE, '0', rendered, '-l', live])

    def start(self, args):
        env = dict(os.environ, LD_LIBRARY_PATH='/opt/muos/extra/lib')
        self.process = subprocess.Popen(args, env=env, stdin=subprocess.DEVNULL,
                                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def stop_setup(_signum, _frame):
    raise KeyboardInterrupt


def main():
    message = SetupMessage()
    for signum in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(signum, stop_setup)
    try:
        if ctypes.CDLL(None).prctl(15, b'rerac2-port', 0, 0, 0) != 0:
            raise RuntimeError('Could not set the muOS process name.')
        return launch(message)
    except KeyboardInterrupt:
        return 130
    except (OSError, ValueError, RuntimeError) as error:
        message.show(str(error), error=True)
    finally:
        message.close()
    return 1


def launch(message):
    card = PORT.parent.parent
    if card not in CARDS or PORT != card / 'ports/rerac2' or not card.is_mount():
        raise RuntimeError('Install ReRAC2 on a mounted Ports card.')
    with contextlib.ExitStack() as stack:
        stack.enter_context(play_lock(PORT))
        manifest = PORT / 'build.json'
        metadata = json.loads(manifest.read_text()) if manifest.is_file() else {}
        public_layout = metadata.get('state_layout') == 1
        state = PLAYER if public_layout else PORT
        if public_layout:
            try:
                import disc_setup
            except ImportError as error:
                raise RuntimeError('The setup helper is missing. Reinstall rerac2.zip in PortMaster.') from error
            state.mkdir(exist_ok=True)
            if state.is_symlink():
                raise RuntimeError('rerac2-user must be a regular folder on the Ports card.')
            lock_fd = stack.enter_context(play_lock(state))
            disc_setup.verify_package(PORT, state, metadata.get('files'), message.show)
        data = state / 'data'
        owned = (data, state / 'settings.toml', state / 'memcard', state / 'log.txt',
                 ENGINE_CACHE, PROGRAM_SEED, FRAMEBUFFER_LIBRARY)
        if any(path.is_symlink() for path in owned):
            raise RuntimeError('ReRAC2 data, state and log paths must be regular paths on the Ports card.')
        case = benchmark.from_environment(os.environ)
        if case is not None:
            if public_layout and not data.exists():
                data = PORT / 'data'
            validate_data(data)
            benchmark_candidate()
            return run_benchmark(case, data, state)
        ram = Path('/dev')
        if not ram_mount(ram):
            raise RuntimeError('ReRAC2 requires a RAM-backed /dev mount for session files.')
        if not IMAGE.is_file():
            raise RuntimeError('Westonpack 0.2 is missing. Install it using PortMaster Runtime Manager and retry.')
        if public_layout:
            data = disc_setup.prepare_data(PORT, state, message.show, lock_fd)
            message.close()
        else:
            validate_data(data)
        with tempfile.TemporaryDirectory(prefix='rerac2-play-', dir=ram) as session:
            root = Path(session)
            try:
                status = supervise(root, data, state)
                diagnostic = f'Game exit {status}'
            except (OSError, ValueError, RuntimeError) as error:
                status, diagnostic = 1, f'ReRAC2 could not start: {error}'
            if status not in (0, 130, 143):
                try:
                    with (state / 'log.txt').open('w') as log, contextlib.redirect_stdout(log):
                        print(diagnostic)
                        print_log(root / 'game.log', 128 * 1024)
                        print_log(root / 'worker.log', 32 * 1024)
                        print_log(root / 'weston.log', 32 * 1024)
                except OSError as error:
                    print(f'Could not save ReRAC2 log: {error}', file=sys.stderr)
                message.show(f'{diagnostic}\nCheck ports/{state.name}/log.txt on the Ports card.', error=True)
            return status


if __name__ == '__main__':
    if len(sys.argv) == 6 and sys.argv[1] == '--worker':
        sys.exit(worker(Path(sys.argv[2]), sys.argv[3], Path(sys.argv[4]), Path(sys.argv[5])))
    sys.exit(main())
