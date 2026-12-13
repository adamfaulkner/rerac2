"""Scoped muOS foreground registration through the pinned platform module.

Create in the outer controller before entering disposable namespaces. A watcher
owns registration as well as restoration, so killing the controller during the
helper cannot interrupt an OS-state write halfway through. Ordinary snapshots,
logs and receipts belong in the caller's owned run (SD2 on hardware).
"""

import hashlib
import json
import os
from pathlib import Path
import re
import select
import signal
import stat
import subprocess
import time

from namespaces import Linux, NEWNS, PRIVATE, REC, BIND, NOSUID, NODEV, NOEXEC


FILES = [Path('/run/muos/system/foreground_process'), Path('/opt/muos/config/system/foreground_process')]


def same_path(state):
    try:
        current = os.stat(state['path'].name, dir_fd=state['parent_fd'], follow_symlinks=False)
        return stat.S_ISREG(current.st_mode) and (current.st_dev, current.st_ino) == (state['device'], state['inode'])
    except FileNotFoundError:
        return False


def open_states(allowed):
    states = []
    try:
        for path in FILES:
            try:
                fd = os.open(path, os.O_RDWR | os.O_NONBLOCK | os.O_CLOEXEC | os.O_NOFOLLOW)
            except FileNotFoundError:
                continue
            try:
                parent_fd = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
            except BaseException:
                os.close(fd)
                raise
            info = os.fstat(fd)
            state = {'path': path, 'fd': fd, 'parent_fd': parent_fd, 'device': info.st_dev, 'inode': info.st_ino}
            states.append(state)
            if not stat.S_ISREG(info.st_mode) or info.st_size > 4096:
                raise ValueError('Expected a small regular muOS foreground-state file')
            data = os.pread(fd, 4097, 0)
            state['before'] = data
            if len(data) > 4096:
                raise ValueError('Foreground state exceeded its bound')
            if data.strip() not in allowed:
                raise ValueError('Foreground is occupied or not an explicitly allowed frontend: ' + str(path))
        if not states:
            raise ValueError('No existing muOS foreground-state file; refusing to create OS state')
        return states
    except BaseException:
        for state in states:
            os.close(state['fd'])
            os.close(state['parent_fd'])
        raise


def invoke(module, executable, output, log_fd):
    env = {name: os.environ[name] for name in ['TZ', 'LANG', 'LC_ALL'] if name in os.environ}
    env.update(PATH='/usr/bin:/bin', HOME=str(output), TMPDIR=str(output), PM_PIPE=str(output / 'unused-pm-pipe'), DISPLAY_WIDTH='640', DISPLAY_HEIGHT='480', RC_SETTINGS_FILE='0', RC_SAVE_DIR='0', RC_CACHE='0')
    if (output / 'unused-pm-pipe').exists() or (output / 'unused-pm-pipe').is_symlink():
        raise ValueError('Unexpected PortMaster dialog pipe in the owned probe run')
    parent = os.getpid()

    def parent_death():
        Linux().prctl(1, signal.SIGKILL)
        if os.getppid() != parent:
            os._exit(125)

    argv = ['/bin/bash', '--noprofile', '--norc', '-c', 'source "$1"; pm_platform_helper "$2"', 'rerac-foreground', str(module), str(executable)]
    child = subprocess.Popen(argv, env=env, stdin=subprocess.DEVNULL, stdout=log_fd, stderr=subprocess.STDOUT, start_new_session=True, preexec_fn=parent_death)
    try:
        return child.wait(timeout=5)
    finally:
        if child.poll() is None:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()


def restore(states, marker):
    results = []
    for state in states:
        action = 'preserved-replacement'
        if same_path(state):
            current = os.pread(state['fd'], 4097, 0)
            if current == state['before']:
                action = 'already-original'
            elif current == marker:
                os.ftruncate(state['fd'], 0)
                offset = 0
                while offset < len(state['before']):
                    written = os.pwrite(state['fd'], state['before'][offset:], offset)
                    if written <= 0:
                        raise RuntimeError('Foreground restoration stopped making progress')
                    offset += written
                os.fsync(state['fd'])
                if os.pread(state['fd'], 4097, 0) != state['before']:
                    raise RuntimeError('Foreground restoration did not preserve exact bytes')
                action = 'restored'
            else:
                action = 'preserved-foreign-value'
        results.append({'path': str(state['path']), 'device': state['device'], 'inode': state['inode'], 'action': action})
    return results


def isolate_fields(linux, states):
    # Descriptors from before unshare belong to the old mount namespace and
    # cannot be bind sources. Reopen/verify in the clone before hiding paths.
    sources = []
    try:
        for state in states:
            source = os.open(state['path'], os.O_RDWR | os.O_CLOEXEC | os.O_NOFOLLOW)
            sources.append((state, source))
            info = os.fstat(source)
            if (info.st_dev, info.st_ino) != (state['device'], state['inode']):
                raise RuntimeError('Foreground path changed while isolating registration')
        # Only the watcher's tiny private views change. Missing optional fields
        # stay absent even if another process creates them during registration.
        # Original open descriptors still observe global ownership for cleanup.
        for anchor in ['/run', '/opt']:
            linux.mount('tmpfs', anchor, 'tmpfs', NOSUID | NODEV | NOEXEC, 'size=64k,mode=0755')
        for state, source in sources:
            state['path'].parent.mkdir(parents=True, exist_ok=True)
            state['path'].touch(exist_ok=False)
            linux.mount('/proc/self/fd/' + str(source), state['path'], flags=BIND)
    finally:
        for _, source in sources:
            os.close(source)


def watcher(reader, acknowledgement, output_fd, log_fd, states, module, executable, output):
    marker = executable.name.encode()
    result = {'schema': 1, 'watcher_pid': os.getpid(), 'registered': False, 'helper_exit_code': None, 'cleanup_complete': False, 'error': None, 'states': []}
    try:
        os.setsid()
        for signum in [signal.SIGTERM, signal.SIGINT, signal.SIGHUP]:
            signal.signal(signum, signal.SIG_DFL)
        for state in states:
            if not same_path(state) or os.pread(state['fd'], 4097, 0) != state['before']:
                raise RuntimeError('Foreground state changed before registration')
        # The helper sees only the captured state inodes at its actual paths.
        linux = Linux()
        linux.checked(linux.libc.unshare(NEWNS), 'unshare foreground mounts')
        linux.mount(None, '/', flags=PRIVATE | REC)
        isolate_fields(linux, states)
        result['helper_exit_code'] = invoke(module, executable, output, log_fd)
        # The unmodified module returns 1 when its optional legacy file is
        # absent. Require actual state and a silent helper, not exit code alone.
        if result['helper_exit_code'] not in [0, 1] or os.fstat(log_fd).st_size or any(not same_path(state) or os.pread(state['fd'], 4097, 0) != marker for state in states):
            raise RuntimeError('Pinned muOS helper did not complete foreground registration')
        result['registered'] = True
        os.write(acknowledgement, b'R')
        os.close(acknowledgement)
        acknowledgement = None
        while os.read(reader, 1):
            pass
    except BaseException as error:
        result['error'] = type(error).__name__ + ': ' + str(error)
        if acknowledgement is not None:
            try:
                os.write(acknowledgement, b'E')
            except BrokenPipeError:
                pass
    finally:
        try:
            result['states'] = restore(states, marker)
            result['cleanup_complete'] = True
        except BaseException as error:
            result['error'] = (result['error'] or '') + '; cleanup: ' + str(error)
        for state in states:
            os.close(state['fd'])
            os.close(state['parent_fd'])
        if acknowledgement is not None:
            os.close(acknowledgement)
        os.close(reader)
        os.close(log_fd)
        os.write(output_fd, (json.dumps(result) + '\n').encode())
        os.close(output_fd)
    os._exit(0 if result['cleanup_complete'] else 1)


class ForegroundLease:
    def __init__(self, module, expected_sha256, executable, output, allowed_frontends):
        self.module, self.executable, self.output = Path(module), Path(executable), Path(output)
        self.expected = expected_sha256
        self.allowed = {value.encode() for value in allowed_frontends}
        self.writer = self.watcher = None

    def __enter__(self):
        if os.getpid() == 1:
            raise RuntimeError('Foreground lease must be created outside the disposable PID namespace')
        if not self.output.is_absolute() or not self.output.is_dir() or any(path.is_symlink() for path in [self.output, *self.output.parents]):
            raise ValueError('Foreground output must be an existing owned absolute directory')
        if not self.executable.is_absolute() or not re.fullmatch(r'[A-Za-z0-9_+.][A-Za-z0-9_.+-]{0,127}', self.executable.name) or self.executable.is_symlink() or not self.executable.is_file() or not os.access(self.executable, os.X_OK):
            raise ValueError('Foreground must name the actual executable, without a shell command')
        fd = os.open(self.module, os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW)
        try:
            data = os.read(fd, 128 * 1024 + 1)
            if not stat.S_ISREG(os.fstat(fd).st_mode) or len(data) > 128 * 1024 or hashlib.sha256(data).hexdigest() != self.expected:
                raise ValueError('muOS platform module differs from its pin')
        finally:
            os.close(fd)
        module = self.output / 'foreground-module.sh'
        with module.open('xb') as snapshot:
            snapshot.write(data)
        held = set()
        try:
            states = open_states(self.allowed)
            held.update(state[key] for state in states for key in ['fd', 'parent_fd'])
            reader, self.writer = os.pipe2(os.O_CLOEXEC)
            held.add(reader)
            acknowledgement, ready = os.pipe2(os.O_CLOEXEC)
            held.update([acknowledgement, ready])
            output_fd = os.open(self.output / 'foreground-cleanup.json', os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_CLOEXEC, 0o600)
            held.add(output_fd)
            log_fd = os.open(self.output / 'foreground-helper.log', os.O_RDWR | os.O_CREAT | os.O_EXCL | os.O_CLOEXEC, 0o600)
            held.add(log_fd)
            self.watcher = os.fork()
            if self.watcher == 0:
                try:
                    keep = {0, 1, 2, reader, ready, output_fd, log_fd, *(state[key] for state in states for key in ['fd', 'parent_fd'])}
                    for path in Path('/proc/self/fd').iterdir():
                        number = int(path.name)
                        if number not in keep:
                            try:
                                os.close(number)
                            except OSError:
                                pass
                    watcher(reader, ready, output_fd, log_fd, states, module, self.executable, self.output)
                finally:
                    os._exit(1)
            for fd in [reader, ready, output_fd, log_fd]:
                os.close(fd)
                held.remove(fd)
            if not select.select([acknowledgement], [], [], 7)[0] or os.read(acknowledgement, 1) != b'R':
                self.close()
                raise RuntimeError('Foreground registration failed; inspect its owned helper/cleanup logs')
            if any(not same_path(state) or os.pread(state['fd'], 4097, 0) != self.executable.name.encode() for state in states):
                raise RuntimeError('Foreground changed before application launch')
            with (self.output / 'foreground-lease.json').open('x') as receipt:
                json.dump({'module_sha256': self.expected, 'executable': str(self.executable), 'marker': self.executable.name, 'watcher_pid': self.watcher, 'states': [{'path': str(state['path']), 'device': state['device'], 'inode': state['inode'], 'before': state['before'].decode(errors='replace')} for state in states]}, receipt)
            return self
        except BaseException:
            self.close()
            raise
        finally:
            for fd in held:
                os.close(fd)

    def close(self):
        if self.writer is not None:
            os.close(self.writer)
            self.writer = None
        if self.watcher is not None:
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                child, value = os.waitpid(self.watcher, os.WNOHANG)
                if child:
                    self.watcher = None
                    if os.waitstatus_to_exitcode(value) != 0:
                        raise RuntimeError('Foreground cleanup failed; inspect its owned receipt')
                    return
                time.sleep(0.02)
            raise RuntimeError('Foreground cleanup watcher deadline exceeded')

    def __exit__(self, *_):
        self.close()
