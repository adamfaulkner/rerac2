"""Child-only Linux namespaces for the handheld launch runtime and its lab.

Call run() only in a fresh owned worker, never the SSH/controller process.
Mount propagation is made private before mounts. Use a fresh PID-1 where the
kernel supports it, otherwise an owned subreaper guardian with mount/network
isolation. Only the verified PID-1 route can broadcast namespace-wide signals.
"""

import ctypes
import os
import re
from pathlib import Path
import signal
import sys
import time


NEWNS, NEWPID, NEWNET, NEWIPC = 0x00020000, 0x20000000, 0x40000000, 0x08000000
RDONLY, NOSUID, NODEV, NOEXEC, REMOUNT, BIND, REC, PRIVATE = 1, 2, 4, 8, 32, 4096, 16384, 262144
MODES = ('pid', 'mount-net')
_owned_subreapers = set()


class Linux:
    def __init__(self):
        self.libc = ctypes.CDLL(None, use_errno=True)
        self.libc.unshare.argtypes = [ctypes.c_int]
        self.libc.mount.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_ulong, ctypes.c_char_p]
        self.libc.umount2.argtypes = [ctypes.c_char_p, ctypes.c_int]
        self.libc.prctl.argtypes = [ctypes.c_int, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong]

    @staticmethod
    def checked(status, operation):
        if status != 0:
            value = ctypes.get_errno()
            raise OSError(value, operation + ": " + os.strerror(value))

    def mount(self, source, target, filesystem=None, flags=0, data=None):
        encode = lambda value: os.fsencode(value) if value is not None else None
        self.checked(self.libc.mount(encode(source), encode(target), encode(filesystem), flags, encode(data)), f"mount {target}")

    def prctl(self, option, value):
        self.checked(self.libc.prctl(option, value, 0, 0, 0), f"prctl {option}")

    def unmount(self, target):
        self.checked(self.libc.umount2(os.fsencode(target), 0), f'unmount {target}')

    def is_subreaper(self):
        value = ctypes.c_int()
        self.prctl(37, ctypes.addressof(value))  # PR_GET_CHILD_SUBREAPER
        return value.value == 1


def identity():
    result = {}
    for name in ['mnt', 'pid', 'net', 'ipc']:
        try:
            result[name] = os.readlink('/proc/self/ns/' + name)
        except FileNotFoundError:
            if name not in ('pid', 'ipc'):
                raise
            result[name] = None
    return result


def valid_scope(scope):
    """Validate a recorded isolation contract; actual entry checks it again."""
    if not isinstance(scope, dict):
        return False
    before, after = scope.get('before', {}), scope.get('after', {})
    if not isinstance(before, dict) or not isinstance(after, dict) or any(name not in before or name not in after for name in ['mnt', 'net', 'pid', 'ipc']):
        return False
    mode = scope.get('mode', 'pid')  # Retained older PID-1 evidence.
    changed = ['mnt', 'net', 'pid', 'ipc'] if mode == 'pid' else ['mnt', 'net']
    if mode not in MODES or any(not isinstance(before.get(name), str) or not isinstance(after.get(name), str) or before[name] == after[name] for name in changed):
        return False
    if mode == 'pid':
        return type(scope.get('pid')) is int and scope['pid'] == 1
    pid, guardian = scope.get('pid'), scope.get('guardian_pid')
    return (type(pid) is int and pid > 1 and type(guardian) is int and guardian > 1 and pid != guardian and scope.get('subreaper') is True
            and all(before.get(name) == after.get(name) for name in ['pid', 'ipc']))


def scope_record(context):
    return {'pid': os.getpid(), 'before': context.get('before', {}), 'after': context.get('after', {}),
            'mode': context.get('mode', 'pid'), 'guardian_pid': context.get('guardian_pid'),
            'subreaper': context.get('mode') == 'mount-net' and Linux().is_subreaper()}


def require_worker(context):
    if not isinstance(context, dict) or not valid_scope(scope_record(context)) or identity() != context['after']:
        raise RuntimeError('Incomplete owned worker isolation')
    if context.get('mode') == 'mount-net' and (os.getpid() not in _owned_subreapers or os.getppid() != context['guardian_pid']):
        raise RuntimeError('Missing owned subreaper guardian')


def _direct_children():
    """Unreaped direct children cannot have their PIDs reused by another task."""
    parent, children = os.getpid(), []
    for path in Path('/proc').glob('[0-9]*/stat'):
        try:
            fields = path.read_text(errors='replace').rsplit(') ', 1)[1].split()
            if int(fields[1]) == parent:
                children.append(int(path.parent.name))
        except (OSError, ValueError, IndexError):
            continue
    return children


def _cleanup_adopted():
    # This is a fresh single-threaded subreaper. No concurrent wait() may reap
    # these children between inspection and signalling; adopted grandchildren
    # become direct children on the next pass. Never signal a group or PID -1.
    if os.getpid() not in _owned_subreapers or not Linux().is_subreaper() or signal.getsignal(signal.SIGCHLD) == signal.SIG_IGN:
        raise RuntimeError('Refusing descendant cleanup outside an owned subreaper')
    for signum, grace in [(None, 0.25), (signal.SIGTERM, 1), (signal.SIGKILL, 1)]:
        deadline = time.monotonic() + grace
        while True:
            children = _direct_children()
            if signum is not None:
                for pid in children:
                    try:
                        os.kill(pid, signum)
                    except ProcessLookupError:
                        pass
            while True:
                try:
                    child, _ = os.waitpid(-1, os.WNOHANG)
                except ChildProcessError:
                    return
                if child == 0:
                    break
            if time.monotonic() >= deadline:
                break
            time.sleep(0.01)
    while True:
        try:
            child, _ = os.waitpid(-1, os.WNOHANG)
        except ChildProcessError:
            return
        if child == 0:
            raise RuntimeError('Owned subreaper descendants did not terminate/reap')


def _run_mount_net(body, before):
    """Guard one worker on kernels without PID/IPC namespaces."""
    print('owned namespace: mount/network guardian starting', file=sys.stderr, flush=True)
    if len(list(Path('/proc/self/task').iterdir())) != 1 or _direct_children():
        raise ValueError('Mount/network isolation requires a fresh single-threaded worker')
    linux = Linux()
    if linux.is_subreaper():
        raise ValueError('Do not reuse an existing subreaper')
    linux.checked(linux.libc.unshare(NEWNS | NEWNET), 'unshare mount/network')
    linux.mount(None, '/', flags=PRIVATE | REC)
    print('owned namespace: mount/network isolation ready', file=sys.stderr, flush=True)
    guardian, parent = os.getpid(), os.getppid()
    after = identity()
    if any(not before.get(name) or before[name] == after[name] for name in ['mnt', 'net']):
        raise RuntimeError('Incomplete mount/network isolation')
    outer_proc = os.open('/proc', os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    linux.prctl(36, 1)
    _owned_subreapers.add(guardian)
    reader, writer = os.pipe()
    child, active, deadline = None, True, None
    previous = {}

    def forward(signum, _frame):
        nonlocal deadline
        if active and child is not None:
            # On controller death, promptly release mounts for independent
            # foreground/loop watchers; the guardian reaps adopted descendants.
            orphaned = os.getppid() != parent
            try:
                os.kill(child, signal.SIGKILL if orphaned else signum)
            except ProcessLookupError:
                pass
            if deadline is None:
                deadline = time.monotonic() + (0 if orphaned else 10)

    signals = {signal.SIGTERM, signal.SIGINT, signal.SIGHUP}
    mask = signal.pthread_sigmask(signal.SIG_BLOCK, signals)
    try:
        for signum in signals:
            previous[signum] = signal.signal(signum, forward)
        linux.prctl(1, signal.SIGTERM)
        if os.getppid() != parent:
            raise RuntimeError('Controller died before guardian readiness')
        child = os.fork()
    except BaseException:
        os.close(reader)
        os.close(writer)
        os.close(outer_proc)
        _owned_subreapers.discard(guardian)
        linux.prctl(36, 0)
        for signum, handler in previous.items():
            signal.signal(signum, handler)
        signal.pthread_sigmask(signal.SIG_SETMASK, mask)
        raise
    if child == 0:
        os.close(reader)
        status = 1
        try:
            linux.prctl(1, signal.SIGKILL)
            if os.getppid() != guardian:
                raise RuntimeError('Guardian died before worker readiness')
            linux.prctl(36, 1)
            _owned_subreapers.add(os.getpid())

            def interrupted(_signum, _frame):
                raise KeyboardInterrupt

            for signum in signals:
                signal.signal(signum, interrupted)
            signal.pthread_sigmask(signal.SIG_SETMASK, mask)
            os.write(writer, b'R')
            os.close(writer)
            context = {'before': before, 'after': after, 'outer_proc': outer_proc, 'mode': 'mount-net', 'guardian_pid': guardian}
            require_worker(context)
            print('owned namespace: guarded worker ready', file=sys.stderr, flush=True)
            status = body(context)
        except BaseException as error:
            import traceback
            traceback.print_exc()
            status = 130 if isinstance(error, KeyboardInterrupt) else 1
        finally:
            for signum in signals:
                signal.signal(signum, signal.SIG_IGN)
            try:
                _cleanup_adopted()
            except BaseException:
                import traceback
                traceback.print_exc()
                status = 1
            os.close(outer_proc)
        sys.stdout.flush()
        sys.stderr.flush()
        os._exit(status)
    os.close(writer)
    status = 1
    signal.pthread_sigmask(signal.SIG_SETMASK, mask)
    try:
        if os.read(reader, 1) != b'R':
            raise RuntimeError('Owned worker failed before guardian handshake')
        killed_at = None
        while os.waitid(os.P_PID, child, os.WEXITED | os.WNOHANG | os.WNOWAIT) is None:
            if killed_at is not None and time.monotonic() >= killed_at + 2:
                raise RuntimeError('Owned worker survived SIGKILL; kernel recovery may be required')
            if killed_at is None and deadline is not None and time.monotonic() >= deadline:
                os.kill(child, signal.SIGKILL)
                killed_at = time.monotonic()
            time.sleep(0.01)
        active = False
        _, value = os.waitpid(child, 0)
        code = os.waitstatus_to_exitcode(value)
        status = code if code >= 0 else 128 - code
    except BaseException as error:
        import traceback
        traceback.print_exc()
        status = 130 if isinstance(error, KeyboardInterrupt) else 1
    finally:
        active = False
        for signum in signals:
            signal.signal(signum, signal.SIG_IGN)
        try:
            _cleanup_adopted()
        except BaseException:
            import traceback
            traceback.print_exc()
            status = 1
        os.close(reader)
        os.close(outer_proc)
        _owned_subreapers.discard(guardian)
        linux.prctl(36, 0)
        for signum, handler in previous.items():
            signal.signal(signum, handler)
    return status


def readonly_tree(linux, path):
    """Remount only cloned bind mounts, including nested mounts, read-only."""
    prefix = str(path)
    points = []
    preserve = {'noexec': NOEXEC, 'noatime': 1024, 'nodiratime': 2048, 'relatime': 2097152, 'strictatime': 16777216, 'lazytime': 33554432}
    for line in Path('/proc/self/mountinfo').read_text().splitlines():
        fields = line.split()
        target = re.sub(r'\\([0-7]{3})', lambda match: chr(int(match[1], 8)), fields[4])
        if target == prefix or target.startswith(prefix + '/'):
            flags = sum(flag for option, flag in preserve.items() if option in fields[5].split(','))
            points.append((target, flags))
    if not points:
        raise RuntimeError('Missing owned bind-mount tree')
    for target, flags in sorted(points, key=lambda row: len(row[0]), reverse=True):
        linux.mount(None, target, flags=BIND | REMOUNT | RDONLY | NOSUID | NODEV | flags)


def private_run(linux, root):
    # The pinned seatd fixes its socket under /run. Preserve existing OS inputs
    # through read-only cloned mounts; new runtime state stays in owned tmpfs.
    borrowed, private = root / 'ipc/borrowed-run', root / 'ipc/run'
    borrowed.mkdir()
    private.mkdir(mode=0o755)
    linux.mount('/run', borrowed, flags=BIND | REC)
    readonly_tree(linux, borrowed)
    Path('/tmp/rr-original-run').mkdir()
    linux.mount(borrowed, '/tmp/rr-original-run', flags=BIND | REC)
    linux.mount(private, '/run', flags=BIND)
    for entry in Path('/tmp/rr-original-run').iterdir():
        if entry.name != 'seatd.sock':
            (Path('/run') / entry.name).symlink_to(Path('/tmp/rr-original-run') / entry.name)


def setup_paths(root, *, loader_tmp=False):
    """Run files stay on disk; IPC and optional fixed loader aliases use tmpfs."""
    root = Path(root)
    if not root.is_absolute() or any(path.is_symlink() for path in [root, *root.parents]):
        raise ValueError("Namespace work root must be an absolute path without symlinks")
    for name in ['tmp', 'tmp/.X11-unix', 'ipc']:
        path = root / name
        if path.is_symlink() or not path.is_dir():
            raise ValueError("Namespace paths must be prepared owned directories")
    linux = Linux()
    linux.mount('tmpfs', root / 'ipc', 'tmpfs', NOSUID | NODEV | NOEXEC, 'size=4m,mode=0700')
    for name in ['wayland', 'x11', 'shm']:
        (root / 'ipc' / name).mkdir(mode=0o700)
    if loader_tmp:
        # Crusty's pinned loader creates fixed /tmp symlinks, which vfat cannot
        # store. Only that path view and IPC live in this owned tmpfs; explicit
        # TMPDIR and home/cache/config/data mounts still reach the run's disk.
        (root / 'ipc/loader-tmp').mkdir(mode=0o700)
        linux.mount(root / 'ipc/loader-tmp', '/tmp', flags=BIND)
        Path('/tmp/rr-scratch').mkdir()
        linux.mount(root / 'tmp', '/tmp/rr-scratch', flags=BIND)
        for name in ['home', 'cache', 'config', 'data']:
            (root / 'tmp' / name).mkdir()
            (Path('/tmp') / name).mkdir()
            linux.mount(root / 'tmp' / name, Path('/tmp') / name, flags=BIND)
        Path('/tmp/.X11-unix').mkdir()
    else:
        linux.mount(root / 'tmp', '/tmp', flags=BIND)
    linux.mount(root / 'ipc/x11', '/tmp/.X11-unix', flags=BIND)
    Path('/tmp/rr-wayland').mkdir(mode=0o700)
    linux.mount(root / 'ipc/wayland', '/tmp/rr-wayland', flags=BIND)
    if not Path('/dev/shm').is_dir():
        raise ValueError('The bridge requires an existing /dev/shm mountpoint')
    linux.mount(root / 'ipc/shm', '/dev/shm', flags=BIND)
    private_run(linux, root)
    return {'tmp': str(root / 'tmp'), 'temporary': '/tmp/rr-scratch' if loader_tmp else '/tmp', 'runtime': '/tmp/rr-wayland', 'x11': '/tmp/.X11-unix', 'shm': '/dev/shm', 'run': '/run', 'loader_tmp': loader_tmp}


def cleanup_children(before):
    # kill(-1) is safe only inside this freshly created PID namespace. It cannot
    # target ancestor namespaces, and PID 1 itself is excluded by kill(2).
    if os.getpid() != 1 or identity()['pid'] == before['pid']:
        raise RuntimeError("Refusing namespace cleanup outside the owned PID-1")
    # Let helpers finish in response to their server's clean disconnect before
    # escalating signals. A detached or hung child is still bounded below.
    grace = time.monotonic() + 0.25
    while time.monotonic() < grace:
        try:
            child, _ = os.waitpid(-1, os.WNOHANG)
        except ChildProcessError:
            return
        if child == 0:
            time.sleep(0.01)
    for signum in [signal.SIGTERM, signal.SIGKILL]:
        try:
            os.kill(-1, signum)
        except ProcessLookupError:
            pass
        deadline = time.monotonic() + 1
        while time.monotonic() < deadline:
            try:
                child, _ = os.waitpid(-1, os.WNOHANG)
            except ChildProcessError:
                return
            if child == 0:
                time.sleep(0.01)
    raise RuntimeError("Owned namespace descendants did not terminate/reap")


def run(body, *, mode=None):
    """Run one trusted callback as a new namespace init, returning its status."""
    if os.getpid() == 1:
        raise ValueError("Do not enter namespaces from an existing PID-1")
    before = identity()
    if mode not in (None, *MODES):
        raise ValueError('Unknown namespace mode')
    selected = mode or ('pid' if before.get('pid') and before.get('ipc') else 'mount-net')
    if selected == 'mount-net':
        return _run_mount_net(body, before)
    if not before.get('pid') or not before.get('ipc'):
        raise ValueError('PID/IPC namespaces are unavailable')
    linux = Linux()
    # Keep an original-proc descriptor only for trusted lifecycle diagnostics.
    # subprocess close_fds prevents this from reaching the game/helpers.
    outer_proc = os.open('/proc', os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    linux.checked(linux.libc.unshare(NEWNS | NEWPID | NEWNET | NEWIPC), 'unshare mount/PID/network/IPC')
    linux.mount(None, '/', flags=PRIVATE | REC)
    reader, writer = os.pipe()
    child = os.fork()
    if child:
        os.close(writer)
        active = True

        def forward(signum, _frame):
            if active:
                try:
                    os.kill(child, signum)
                except ProcessLookupError:
                    pass

        for signum in [signal.SIGTERM, signal.SIGINT, signal.SIGHUP]:
            signal.signal(signum, forward)
        try:
            if os.read(reader, 1) != b'R':
                raise RuntimeError("Namespace init failed before parent-death handshake")
            # WNOWAIT keeps the PID reserved until forwarding is disabled,
            # avoiding a signal race with PID reuse after a normal waitpid.
            os.waitid(os.P_PID, child, os.WEXITED | os.WNOWAIT)
            active = False
            _, status = os.waitpid(child, 0)
            value = os.waitstatus_to_exitcode(status)
            return value if value >= 0 else 128 - value
        finally:
            os.close(reader)
            os.close(outer_proc)
    os.close(reader)
    status = 1
    try:
        linux.prctl(1, signal.SIGKILL)  # PR_SET_PDEATHSIG

        def interrupted(_signum, _frame):
            raise KeyboardInterrupt

        for signum in [signal.SIGTERM, signal.SIGINT, signal.SIGHUP]:
            signal.signal(signum, interrupted)
        # If the parent died before prctl, this pipe has no reader and fails;
        # after prctl, parent death forcibly ends this PID-1 and its descendants.
        os.write(writer, b'R')
        os.close(writer)
        linux.mount('proc', '/proc', 'proc', NOSUID | NODEV | NOEXEC)
        after = identity()
        if os.getpid() != 1 or any(before[name] == after[name] for name in before):
            raise RuntimeError("Incomplete private namespace setup")
        status = body({'before': before, 'after': after, 'outer_proc': outer_proc})
    except BaseException as error:
        import traceback
        traceback.print_exc()
        status = 130 if isinstance(error, KeyboardInterrupt) else 1
    finally:
        for signum in [signal.SIGTERM, signal.SIGINT, signal.SIGHUP]:
            signal.signal(signum, signal.SIG_IGN)
        try:
            cleanup_children(before)
        except BaseException:
            import traceback
            traceback.print_exc()
            status = 1
        os.close(outer_proc)
    sys.stdout.flush()
    sys.stderr.flush()
    os._exit(status)
