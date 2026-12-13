"""Owned headless Weston lifecycle; no global process kills or shell eval."""

import os
import json
from pathlib import Path
import re
import stat
import signal
import subprocess
import time

from namespaces import Linux, BIND, REMOUNT, RDONLY, NODEV, NOSUID, require_worker

STOP_MARKER = 'RERAC_OWNED_WESTON_STOP_BEGIN'


def environment(bundle, *, temporary='/tmp', shell='kiosk'):
    if shell not in ('kiosk', 'desktop'):
        raise ValueError('Unsupported pinned Weston shell')
    bundle = str(bundle)
    env = {key: value for key, value in os.environ.items() if not key.startswith(('RC_', 'WGPU_', 'MESA_', 'CRUSTY_', 'WESTON_', 'XWAYLAND_', 'ALSA_', 'PIPEWIRE_', 'PULSE_')) and key not in ['LD_PRELOAD', 'LD_LIBRARY_PATH', 'DISPLAY', 'WAYLAND_DISPLAY', 'WAYLAND_SOCKET', 'EGL_PLATFORM']}
    library = bundle + '/lib_aarch64'
    modules = library + '/libweston-14'
    mapping = {'headless-backend.so': modules + '/headless-backend.so',
               shell + '-shell.so': library + '/weston/' + shell + '-shell.so',
               'xwayland.so': modules + '/xwayland.so'}
    env.update(LD_LIBRARY_PATH=library, XDG_RUNTIME_DIR='/tmp/rr-wayland',
               HOME='/tmp/home', XDG_CACHE_HOME='/tmp/cache', XDG_CONFIG_HOME='/tmp/config', XDG_DATA_HOME='/tmp/data', TMPDIR=temporary,
               WESTON_MODULE_MAP=';'.join(f'{key}={value}' for key, value in mapping.items()) + ';',
               WESTON_DATA_DIR=bundle + '/data', WESTON_LIBEXEC_DIR=bundle + '/libexec',
               WESTON_HEADLESS_WIDTH='640', WESTON_HEADLESS_HEIGHT='480', WESTON_NO_HEADLESS_INPUT='1', WESTON_KIOSK_NO_RESIZE='1',
               LIBSEAT_BACKEND='seatd', SEATD_VTBOUND='0', SEATD_SOCK='/run/seatd.sock',
               XWAYLAND_LD_LIBRARY_PATH=library + '/graphics/mesa_x11_stub', XKB_CONFIG_ROOT='/tmp/share/xkb',
               RC_SETTINGS_FILE='0', RC_SAVE_DIR='0', RC_CACHE='0', RC_AUDIO='0')
    return env


def resources(bundle):
    linux = Linux()
    for name in ['fonts', 'share']:
        source = Path(bundle) / name
        if not source.is_dir():
            raise ValueError('Missing pinned runtime resource: ' + name)
        target = Path('/tmp') / name
        target.mkdir()
        linux.mount(source, target, flags=BIND)
        linux.mount(None, target, flags=BIND | REMOUNT | RDONLY | NOSUID | NODEV)
    for name in ['home', 'cache', 'config', 'data']:
        path = Path('/tmp') / name
        if path.is_symlink():
            raise ValueError('Runtime home/cache resource is a symlink')
        path.mkdir(exist_ok=True)


def process_table():
    rows = {}
    for item in Path('/proc').glob('[0-9]*/stat'):
        try:
            fields = item.read_text(errors='replace').rsplit(') ', 1)[1].split()
            args = (item.parent / 'cmdline').read_bytes().split(b'\0')
            rows[int(item.parent.name)] = {'ppid': int(fields[1]), 'start': fields[19], 'args': [os.fsdecode(arg) for arg in args if arg]}
        except (OSError, ValueError):
            continue
    return rows


def server_leader(child, rows, tokens=('--socket=wayland-rerac', '--backend=headless')):
    def distance(pid):
        count, seen = 0, set()
        while pid in rows and pid not in seen:
            if pid == child.pid:
                return count
            seen.add(pid)
            pid = rows[pid]['ppid']
            count += 1
        return None

    candidates = []
    for pid, row in rows.items():
        depth = distance(pid)
        if depth is not None and row['args'] and Path(row['args'][0]).name != 'proot' and all(token in row['args'] for token in tokens):
            candidates.append((depth, pid))
    if not candidates:
        raise RuntimeError('Cannot identify the owned compositor process')
    _, pid = min(candidates)
    return {'pid': pid, 'start': rows[pid]['start']}


def stop(child, leader):
    if child.poll() is not None:
        return {'exit_code': child.returncode, 'forced': False}
    # Signal only the actual compositor first. Broadcasting to its seatd and
    # Xwayland children at the same instant can corrupt their shutdown ordering.
    current = process_table().get(leader['pid'])
    if current and current['start'] == leader['start']:
        try:
            os.kill(leader['pid'], signal.SIGTERM)
        except ProcessLookupError:
            pass
    try:
        child.wait(timeout=2)
        return {'exit_code': child.returncode, 'forced': False}
    except subprocess.TimeoutExpired:
        os.killpg(child.pid, signal.SIGKILL)
        child.wait(timeout=2)
        return {'exit_code': child.returncode, 'forced': True}


def compositor(arguments, env, output, client, context):
    """Start an owned compositor, call the client only after both sockets exist."""
    require_worker(context)
    output = Path(output)
    with (output / 'weston.stdout').open('xb') as log:
        child = subprocess.Popen(arguments, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        leader = None
        try:
            deadline = time.monotonic() + 20
            while time.monotonic() < deadline:
                if child.poll() is not None:
                    raise RuntimeError(f'Owned Weston exited before readiness ({child.returncode})')
                wayland = Path('/tmp/rr-wayland/wayland-rerac')
                displays = [path for path in Path('/tmp/.X11-unix').iterdir() if re.fullmatch(r'X[0-9]+', path.name) and stat.S_ISSOCK(path.stat().st_mode)]
                if wayland.is_socket() and len(displays) == 1:
                    rows = process_table()
                    leader = server_leader(child, rows)
                    with (output / 'server-processes.json').open('x') as record:
                        json.dump({'leader': leader, 'processes': rows}, record)
                    result = client(':' + displays[0].name[1:])
                    break
                time.sleep(0.02)
            else:
                raise RuntimeError('Owned Weston socket startup deadline exceeded')
        finally:
            log.write(('\n' + STOP_MARKER + '\n').encode())
            log.flush()
            if leader is None:
                if child.poll() is None:
                    os.killpg(child.pid, signal.SIGKILL)
                    child.wait(timeout=2)
                shutdown = {'exit_code': child.returncode, 'forced': True}
            else:
                shutdown = stop(child, leader)
            with (output / 'server-exit.json').open('x') as record:
                json.dump(shutdown, record)
        if shutdown['exit_code'] != 0 or shutdown['forced']:
            raise RuntimeError(f'Owned Weston did not stop cleanly: {shutdown}')
        return result


def server(arguments, env, output, client, context, seat_arguments):
    """Use a private, non-VT seatd; the bundled builtin backend aborts on close."""
    require_worker(context)
    output = Path(output)
    with (output / 'seatd.stdout').open('xb') as log:
        child = subprocess.Popen(seat_arguments, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        leader = None
        try:
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                if child.poll() is not None:
                    raise RuntimeError(f'Owned seatd exited before readiness ({child.returncode})')
                if Path(env['SEATD_SOCK']).is_socket():
                    rows = process_table()
                    leader = server_leader(child, rows, ())
                    with (output / 'seatd-processes.json').open('x') as record:
                        json.dump({'leader': leader, 'processes': rows}, record)
                    result = compositor(arguments, env, output, client, context)
                    break
                time.sleep(0.02)
            else:
                raise RuntimeError('Owned seatd socket startup deadline exceeded')
        finally:
            if leader is None:
                if child.poll() is None:
                    os.killpg(child.pid, signal.SIGKILL)
                    child.wait(timeout=2)
                shutdown = {'exit_code': child.returncode, 'forced': True}
            else:
                shutdown = stop(child, leader)
            with (output / 'seatd-exit.json').open('x') as record:
                json.dump(shutdown, record)
        if shutdown['exit_code'] != 0 or shutdown['forced']:
            raise RuntimeError(f'Owned seatd did not stop cleanly: {shutdown}')
        return result
