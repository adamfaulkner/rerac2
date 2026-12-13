"""Own the H700 framebuffer mode for the lifetime of the display worker."""

from contextlib import contextmanager
import fcntl
import os
import stat
import struct
import sys

GET_VAR, PUT_VAR, GET_FIX = 0x4600, 0x4601, 0x4602
WIDTH, HEIGHT, SLOTS = 640, 480, 4


def read_mode(fd, request, length):
    result = bytearray(length)
    fcntl.ioctl(fd, request, result, True)
    return result


def geometry(mode):
    return struct.unpack_from('=7I', mode)


@contextmanager
def four_buffers():
    """Use existing framebuffer memory, then restore the original mode."""
    try:
        fd = os.open('/dev/fb0', os.O_RDWR | os.O_CLOEXEC | os.O_NOFOLLOW)
    except OSError as error:
        print(f'H700 framebuffer pacing unavailable ({error})', file=sys.stderr)
        yield False
        return
    try:
        if not stat.S_ISCHR(os.fstat(fd).st_mode):
            raise ValueError('The framebuffer is not a character device')
        try:
            original = read_mode(fd, GET_VAR, 160)
            fixed = read_mode(fd, GET_FIX, 80)
        except OSError as error:
            print(f'H700 framebuffer pacing unavailable ({error})', file=sys.stderr)
            yield False
            return
        width, height, virtual_width, virtual_height, x, y, bpp = geometry(original)
        memory = struct.unpack_from('=I', fixed, 24)[0]
        stride = struct.unpack_from('=I', fixed, 48)[0]
        if ((width, height, virtual_width, virtual_height, x, bpp) != (WIDTH, HEIGHT, WIDTH, HEIGHT * 2, 0, 32)
                or y not in (0, HEIGHT) or stride != WIDTH * 4 or memory < stride * HEIGHT * SLOTS):
            print('H700 framebuffer pacing unavailable (unexpected geometry or backing capacity)', file=sys.stderr)
            yield False
            return

        requested = bytearray(original)
        struct.pack_into('=III', requested, 12, HEIGHT * SLOTS, 0, 0)
        struct.pack_into('=I', requested, 84, 0)  # FB_ACTIVATE_NOW
        try:
            fcntl.ioctl(fd, PUT_VAR, bytearray(requested), True)
            actual = read_mode(fd, GET_VAR, 160)
            if (geometry(actual) != geometry(requested) or actual[24:84] != original[24:84]
                    or read_mode(fd, GET_FIX, 80) != fixed):
                raise RuntimeError('The framebuffer did not retain the requested mode')
            print('H700 framebuffer pacing uses four slots', file=sys.stderr)
            yield True
        finally:
            # The worker scope has already stopped the only producer. Avoid
            # overwriting a mode or backing allocation belonging to another owner.
            current = read_mode(fd, GET_VAR, 160)
            if (current[:16] not in (original[:16], requested[:16]) or current[24:84] != original[24:84]
                    or read_mode(fd, GET_FIX, 80) != fixed):
                raise RuntimeError('Framebuffer ownership changed before restoration')
            fcntl.ioctl(fd, PUT_VAR, bytearray(original), True)
            if geometry(read_mode(fd, GET_VAR, 160)) != geometry(original):
                raise RuntimeError('The framebuffer did not restore its original geometry')
            print('H700 framebuffer mode restored', file=sys.stderr)
    finally:
        os.close(fd)
