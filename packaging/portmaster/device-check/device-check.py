"""Run the native ReRAC2 GLES probe and report the outcome on muOS."""

import ctypes
import fcntl
import json
import os
from pathlib import Path
import subprocess


PORT = Path(__file__).resolve().parent


def run_probe(log):
    log.write('ReRAC2 Setup · OpenGL ES integer-texture check\n')
    env = {key: value for key, value in os.environ.items()
           if not key.startswith(('LD_', 'MESA_', 'LIBGL_', 'EGL_', 'GALLIUM_', '__EGL_'))
           and key not in ('DISPLAY', 'WAYLAND_DISPLAY', 'WAYLAND_SOCKET')}
    try:
        result = subprocess.run([PORT / 'gles31-probe'], env=env, cwd=PORT, capture_output=True,
                                text=True, timeout=20, check=False)
        log.write(result.stdout)
        log.write(result.stderr)
        if result.returncode:
            log.write(f'GLES probe exit status {result.returncode}\n')
            return False
        info = json.loads(result.stdout)
        return info['passed'] is True and info['pixel'] == [36, 64, 128, 255]
    except (OSError, ValueError, KeyError, subprocess.TimeoutExpired) as error:
        log.write(f'GLES probe could not finish: {error}\n')
        return False


def main():
    sd2 = Path('/mnt/sdcard')
    if not PORT.is_relative_to(sd2) or not os.path.ismount(sd2):
        raise SystemExit('ReRAC2 Setup requires a mounted SD2.')
    if ctypes.CDLL(None).prctl(15, b'rerac2-setup', 0, 0, 0) != 0:
        raise SystemExit('ReRAC2 Setup could not register its process name.')

    log_path = PORT / 'log.txt'
    fd = os.open(log_path, os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW, 0o644)
    with os.fdopen(fd, 'w') as log:
        fcntl.flock(log, fcntl.LOCK_EX | fcntl.LOCK_NB)
        log.truncate(0)
        passed = run_probe(log)
        message = 'GLES check passed.' if passed else 'GLES check failed.'
        log.write(message + '\n')
        log.flush()
        print(message, flush=True)
        if Path('/dev/fb0').exists():
            viewer = '/opt/muos/frontend/muxmessage'
            try:
                subprocess.run([viewer, '0', f'ReRAC2 Setup\n\n{message}\nDetails: rerac2setup/log.txt', '-d', '4'],
                               stdout=log, stderr=log, timeout=8, check=False)
            except (OSError, subprocess.TimeoutExpired) as error:
                log.write(f'Could not show the on-screen result: {error}\n')
    return 0 if passed else 1


if __name__ == '__main__':
    raise SystemExit(main())
