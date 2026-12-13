"""Read-only owned loop leases, including Linux 4.9's non-atomic setup.

The runtime image is a unique run-owned copy. An optional compressed game image
is restricted to its exact immutable SD2 lab release and held under an exclusive
advisory lock; callers must also hold the normal single-run lock and reuse its
publication receipt. A detached watcher holds the exact image/device descriptors
before SET_FD and releases only that inode after the controller's pipe closes.
Runtime workers must not inherit the pipe writer. Never use a shared installed
OS image directly.
"""

import errno
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import stat
import struct
import sys
import time

from namespaces import Linux, RDONLY, NOSUID, NODEV, identity


SET_FD, CLR_FD, SET_STATUS, GET_STATUS, GET_FREE = 0x4C00, 0x4C01, 0x4C04, 0x4C05, 0x4C82
READ_ONLY, AUTOCLEAR = 1, 4
INFO = struct.Struct('<QQQQQIIII64s64s32sQQ')


def status(fd):
    data = bytearray(INFO.size)
    fcntl.ioctl(fd, GET_STATUS, data, True)
    return INFO.unpack(data)


def owns(values, image):
    return values[0] == image.st_dev and values[1] == image.st_ino


def arm_autoclear(fd, token):
    values = list(status(fd))
    values[8] |= AUTOCLEAR
    values[9] = token.encode()[:63]
    fcntl.ioctl(fd, SET_STATUS, INFO.pack(*values))


def attachments():
    """Read-only identity snapshot; never clear any enumerated device."""
    result = {}
    for entry in Path('/sys/block').glob('loop[0-9]*'):
        try:
            fd = os.open('/dev/' + entry.name, os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW)
        except FileNotFoundError:
            continue
        try:
            values = status(fd)
            result[entry.name] = list(values[:9])
        except OSError as error:
            if error.errno != errno.ENXIO:
                raise
        finally:
            os.close(fd)
    return result


def same_attachment(device, image):
    fd = os.open(device, os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW)
    try:
        return owns(status(fd), image)
    except OSError as error:
        if error.errno == errno.ENXIO:
            return False
        raise
    finally:
        os.close(fd)


def game_lease_paths(image, output, release_id):
    if not isinstance(release_id, str) or not re.fullmatch(r'[a-f0-9]{64}', release_id):
        return False
    image, output = Path(image), Path(output)
    expected = Path('/mnt/sdcard/rerac/lab/releases') / ('sha256-' + release_id) / 'game.squashfs'
    runs = Path('/mnt/sdcard/rerac/lab/runs')
    return (image == expected and output.name == 'game-lease' and output.parent.parent == runs
            and bool(re.fullmatch(r'[0-9]{8}T[0-9]{6}Z-[a-z0-9-]+', output.parent.name)))


def watcher(reader, acknowledgement, device_fd, image_fd, output_fd, device, image):
    result = {'schema': 1, 'device': device, 'watcher_pid': os.getpid(), 'owned_image_device': image.st_dev, 'owned_image_inode': image.st_ino, 'released': False, 'error': None}
    try:
        os.setsid()
        for signum in [signal.SIGTERM, signal.SIGINT, signal.SIGHUP]:
            signal.signal(signum, signal.SIG_DFL)
        os.write(acknowledgement, b'R')
        os.close(acknowledgement)
        while os.read(reader, 1):
            pass
        try:
            values = status(device_fd)
        except OSError as error:
            if error.errno != errno.ENXIO:
                raise
            values = None
        result['owned_when_closing'] = values is not None and owns(values, image)
        result['observed_flags'] = values[8] if values is not None else None
        if values is not None and owns(values, image):
            # CLR_FD is lazy for a still-mounted device on supported kernels;
            # the last mount/descriptor release completes AUTOCLEAR. We never
            # issue it for an unrelated image, including allocation races.
            fcntl.ioctl(device_fd, CLR_FD)
        os.close(device_fd)
        device_fd = None
        deadline = time.monotonic() + 4
        while same_attachment(device, image):
            if time.monotonic() >= deadline:
                raise RuntimeError('Owned loop image remained attached after controller exit')
            time.sleep(0.02)
        result['released'] = True
    except BaseException as error:
        result['error'] = type(error).__name__ + ': ' + str(error)
    finally:
        if device_fd is not None:
            os.close(device_fd)
        os.close(image_fd)
        os.close(reader)
        os.write(output_fd, (json.dumps(result) + '\n').encode())
        os.close(output_fd)
    os._exit(0 if result['released'] else 1)


class LoopLease:
    def __init__(self, image, expected_sha256, output, *, verify_content=True, game_release_id=None, shared_port_runtime=False):
        self.image, self.output = Path(image), Path(output)
        self.expected = expected_sha256
        self.verify_content = verify_content
        self.game_release_id = game_release_id
        self.shared_port_runtime = shared_port_runtime
        self.writer = self.watcher = self.device_fd = None
        self.device = None
        self.cleanup_path = None

    def __enter__(self):
        if os.getpid() == 1:
            raise RuntimeError('Create loop leases in the controller before entering the owned PID namespace')
        if sys.byteorder != 'little' or INFO.size != 232:
            raise RuntimeError('Unsupported loop_info64 ABI')
        if not self.image.is_absolute() or any(path.is_symlink() for path in [self.image, *self.image.parents]):
            raise ValueError('Loop image must be an absolute, unlinked path')
        if self.shared_port_runtime:
            if self.game_release_id is not None or self.image != Path('/mnt/sdcard/rerac/port/runtime.squashfs'):
                raise ValueError('Shared port runtime must use its fixed SD2 path')
        elif self.game_release_id is None:
            if self.image.parent != self.output:
                raise ValueError('Runtime image must be directly inside its owned run')
        else:
            if (not game_lease_paths(self.image, self.output, self.game_release_id) or not self.output.is_dir()
                    or any(path.is_symlink() for path in [self.output, *self.output.parents])):
                raise ValueError('Compressed game image and lease must use their exact SD2 lab paths')
        image_fd = os.open(self.image, os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW)
        try:
            image = os.fstat(image_fd)
            if not stat.S_ISREG(image.st_mode) or image.st_nlink != 1:
                raise ValueError('Loop image must have a unique regular-file inode')
            if self.game_release_id is not None or self.shared_port_runtime:
                try:
                    fcntl.flock(image_fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    raise ValueError('Compressed game image is already leased') from None
                if any((entry[0], entry[1]) == (image.st_dev, image.st_ino) for entry in attachments().values()):
                    raise ValueError('Compressed game image is already attached to a loop device')
            magic = os.pread(image_fd, 4, 0)
            digest = None
            if self.verify_content:
                digest = hashlib.sha256()
                with os.fdopen(os.dup(image_fd), 'rb') as source:
                    for block in iter(lambda: source.read(1024 * 1024), b''):
                        digest.update(block)
            if magic != b'hsqs' or digest is not None and digest.hexdigest() != self.expected:
                raise ValueError('Runtime squashfs magic/hash differs from its pin')
            control = os.open('/dev/loop-control', os.O_RDWR | os.O_CLOEXEC | os.O_NOFOLLOW)
            try:
                for attempt in range(8):
                    number = fcntl.ioctl(control, GET_FREE)
                    self.device = '/dev/loop' + str(number)
                    self.device_fd = os.open(self.device, os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW)
                    if not stat.S_ISBLK(os.fstat(self.device_fd).st_mode):
                        raise ValueError('Allocated loop path is not a block device')
                    self._watch(image_fd, image, attempt)
                    try:
                        fcntl.ioctl(self.device_fd, SET_FD, image_fd)
                    except OSError as error:
                        self.close()
                        if error.errno == errno.EBUSY:
                            continue
                        raise
                    arm_autoclear(self.device_fd, 'rerac:' + self.output.name)
                    values = status(self.device_fd)
                    if not owns(values, image) or values[8] & (READ_ONLY | AUTOCLEAR) != READ_ONLY | AUTOCLEAR or values[3] or values[4]:
                        raise RuntimeError('Owned loop is not whole-image read-only/autoclear')
                    with (self.output / 'loop-lease.json').open('x') as receipt:
                        json.dump({'device': self.device, 'image': str(self.image), 'sha256': self.expected, 'content_reverified': self.verify_content, 'device_id': image.st_dev, 'inode': image.st_ino, 'flags': values[8], 'watcher_pid': self.watcher, 'cleanup': self.cleanup_path.name}, receipt)
                    return self
                raise RuntimeError('No loop device was available after bounded allocation retries')
            finally:
                os.close(control)
        except BaseException:
            self.close()
            raise
        finally:
            os.close(image_fd)

    def _watch(self, image_fd, image, attempt):
        self.cleanup_path = self.output / ('loop-cleanup-' + str(attempt) + '.json')
        output_fd = os.open(self.cleanup_path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_CLOEXEC, 0o600)
        reader, self.writer = os.pipe2(os.O_CLOEXEC)
        acknowledgement, ready = os.pipe2(os.O_CLOEXEC)
        self.watcher = os.fork()
        if self.watcher == 0:
            try:
                # In particular, don't retain an older lease's pipe writer.
                # Otherwise a killed controller could leave nested watchers
                # keeping each other or an unrelated lease alive.
                keep = {0, 1, 2, reader, ready, self.device_fd, image_fd, output_fd}
                for path in Path('/proc/self/fd').iterdir():
                    fd = int(path.name)
                    if fd not in keep:
                        try:
                            os.close(fd)
                        except OSError as error:
                            if error.errno != errno.EBADF:
                                raise
                watcher(reader, ready, self.device_fd, image_fd, output_fd, self.device, image)
            finally:
                os._exit(1)
        os.close(output_fd)
        os.close(reader)
        os.close(ready)
        try:
            if os.read(acknowledgement, 1) != b'R':
                raise RuntimeError('Loop cleanup watcher did not become ready')
        finally:
            os.close(acknowledgement)

    def close(self):
        if self.device_fd is not None:
            os.close(self.device_fd)
            self.device_fd = None
        if self.writer is not None:
            os.close(self.writer)
            self.writer = None
        if self.watcher is not None:
            deadline = time.monotonic() + 6
            while True:
                child, value = os.waitpid(self.watcher, os.WNOHANG)
                if child:
                    self.watcher = None
                    if os.waitstatus_to_exitcode(value) != 0:
                        raise RuntimeError('Loop cleanup failed; inspect ' + str(self.cleanup_path))
                    break
                if time.monotonic() >= deadline:
                    raise RuntimeError('Loop cleanup watcher deadline exceeded')
                time.sleep(0.02)

    def __exit__(self, *_):
        self.close()


def mount_runtime(device, target, context, lease):
    target = Path(target)
    from namespaces import require_worker
    require_worker(context)
    if not target.is_absolute() or any(path.is_symlink() for path in [target, *target.parents]) or not target.is_dir() or any(target.iterdir()):
        raise ValueError('Runtime mountpoint must be an empty owned absolute directory')
    if not re.fullmatch(r'/dev/loop[0-9]+', device) or device != lease.get('device'):
        raise ValueError('Expected the controller-owned loop device path')
    fd = os.open(device, os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW)
    try:
        values = status(fd)
        if (values[0], values[1]) != (lease['device_id'], lease['inode']) or values[8] & (READ_ONLY | AUTOCLEAR) != READ_ONLY | AUTOCLEAR:
            raise ValueError('Runtime device identity or read-only/autoclear flags changed')
        Linux().mount(device, target, 'squashfs', RDONLY | NOSUID | NODEV)
    finally:
        os.close(fd)
