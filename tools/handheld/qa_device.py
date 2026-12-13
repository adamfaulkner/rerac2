"""Run a QA case through the installed PortMaster runtime and MuOS app handoff."""

import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import time

import muos_app_run as mux

PORT = Path('/mnt/sdcard/ports/rerac2')
LAUNCHER = Path('/mnt/sdcard/roms/PORTS/ReRAC2.sh')
FOREGROUND = Path('/opt/muos/config/system/foreground_process')


def handoff_paths():
    runtime = Path('/run/muos')
    if (runtime / 'action').is_file():
        return runtime / 'action', runtime / 'application', runtime / 'content', runtime / 'safe_quit'
    return mux.ACT, mux.APP, mux.ROM, mux.ACK


def data_identity():
    build = PORT / 'build.json'
    metadata = json.loads(build.read_text()) if build.is_file() else {}
    player_data = PORT.with_name('rerac2-user') / 'data'
    data = player_data if metadata.get('state_layout') == 1 and player_data.exists() else PORT / 'data'
    manifest = data / 'extract-info.json'
    return {'data_manifest_sha256': hashlib.sha256(manifest.read_bytes()).hexdigest()}


def validate_stage(value):
    path = Path(value)
    if (not re.fullmatch(r'/tmp/rerac2-qa-[a-zA-Z0-9]{8}', str(path))
            or path.resolve(strict=True) != path or not path.is_dir()
            or path.stat().st_uid != os.geteuid() or path.stat().st_mode & 0o077):
        raise ValueError('Invalid private QA stage')
    return path


def mount(stage, digest):
    if (stage / 'candidate').exists():
        raise RuntimeError('QA engine already mounted')
    image = stage / 'engine.sqfs'
    with image.open('rb') as source:
        if hashlib.file_digest(source, 'sha256').hexdigest() != digest:
            raise RuntimeError('QA image did not match the host digest')
    candidate = Path(tempfile.mkdtemp(prefix='rerac2-candidate-', dir='/tmp'))
    try:
        subprocess.run(['mount', '-t', 'squashfs', '-o', 'ro,loop,nodev,nosuid', str(image), str(candidate)], check=True)
    except BaseException:
        candidate.rmdir()
        raise
    (stage / 'candidate').write_text(str(candidate))


def candidate_for(stage):
    candidate = Path((stage / 'candidate').read_text())
    if (candidate.parent != Path('/tmp') or not candidate.name.startswith('rerac2-candidate-')
            or candidate.resolve(strict=True) != candidate or not candidate.is_dir()
            or candidate.stat().st_uid != os.geteuid() or candidate.stat().st_mode & 0o077):
        raise ValueError('Invalid staged QA engine mount')
    return candidate


def unmount(stage):
    receipt = stage / 'candidate'
    if receipt.exists():
        candidate = candidate_for(stage)
        subprocess.run(['umount', str(candidate)], check=True)
        candidate.rmdir()
        receipt.unlink()


def replace_once(text, token, value):
    if text.count(token) != 1:
        raise ValueError(f'Installed launcher lacks the expected integration point {token!r}')
    return text.replace(token, value, 1)


def stage_launcher(root, env, timeout):
    runtime = root / 'runtime'
    # Follow runtime helper links into a private copy so writing the staged
    # launcher and route never touches the installed SD2 runtime.
    shutil.copytree(PORT / 'runtime', runtime)
    launcher = runtime / 'run-port.py'
    launcher_text = replace_once(launcher.read_text(), 'PORT = Path(__file__).resolve().parents[1]',
                                 f'PORT = Path({str(PORT)!r})')
    # A QA trace needs its entry and early actor events as well as the end receipt.
    launcher_text = replace_once(launcher_text, "print_log(root / 'game.log', 2 * 1024 * 1024)",
                                 "print_log(root / 'game.log', sys.maxsize)")
    launcher.write_text(launcher_text)
    (runtime / 'benchmark.py').write_text(
        'import os\n\n'
        'def from_environment(env):\n'
        f'    return ("qa", {timeout}, "1") if env.get("RERAC2_BENCH_CASE") == "qa" else None\n\n'
        'def environment(*case):\n'
        f'    return {env!r}\n')
    wrapper = root / 'launch.sh'
    wrapper.write_text(replace_once(LAUNCHER.read_text(), '"$port/runtime/run-port.py"', shlex.quote(str(launcher))))
    wrapper.chmod(0o700)
    return wrapper


def game_process(expected=None):
    for entry in Path('/proc').glob('[0-9]*'):
        try:
            if (entry / 'comm').read_text().strip() != 'rerac2':
                continue
            info = (entry / 'exe').stat()
            if expected is None or (info.st_dev, info.st_ino) == (expected.st_dev, expected.st_ino):
                return entry
        except OSError:
            continue
    return None


def idle_menu(app, rom, ack):
    if (FOREGROUND.read_text().strip() != 'muxfrontend'
            or any(p.exists() or p.is_symlink() for p in (app, rom, ack)) or game_process()):
        raise RuntimeError('MuOS is using the display')
    current = mux.frontends()
    if len(current) != 1 or current[0]['state'] not in ('R', 'S'):
        raise RuntimeError('Expected one idle MuOS frontend')
    menu = current[0]
    if mux.process(menu['parent'])['argv'] != ['/bin/sh', mux.FRAMEWORK]:
        raise RuntimeError('MuOS frontend did not match the installed launcher')
    return menu


def play(stage, name, timeout, case):
    if not re.fullmatch(r'[a-z0-9-]+', name) or not 10 <= timeout <= 3600:
        raise ValueError('Invalid QA case')
    env = case['env']
    permitted = {'RC_LEVEL', 'RC_QA_TICKS', 'RC_QA_WAYPOINTS', 'RC_QA_ROUTE', 'RC_QA_CAPTURE_EVERY',
                 'RC_QA_CAPTURE_FROM', 'RC_QA_JOURNEY', 'RC_QA_OBJECTIVES', 'RC_QA_STARTING_BOLTS',
                 'RC_QA_STARTING_PROGRESS', 'RC_SAVE_DIR', 'RC_SETTINGS_FILE', 'RC_AUDIO',
                 'RC_SCENES', 'RC_HERO_AT', 'RC_GIVE_ITEMS', 'RC_ITEM_ROWS', 'RC_PLAY_SCRIPT',
                 'RC_MOBY_TRACE', 'RC_MOBY_TRACE_EVERY', 'RC_MOBY_PV'}
    if (env.keys() - permitted or set(map(type, env.values())) != {str}
            or env.get('RC_SAVE_DIR') != '0' or env.get('RC_SETTINGS_FILE') != '0'
            or env.get('RC_AUDIO', '1') not in ('0', '1')):
        raise ValueError('QA case must use disposable settings and saves')
    expected = (candidate_for(stage) / 'rerac2').stat()
    identity = data_identity()
    action, application, content, ack = handoff_paths()
    old = idle_menu(application, content, ack)
    output = stage / name
    output.mkdir()
    started = time.monotonic()
    with tempfile.TemporaryDirectory(prefix='rerac2-qa-runtime-', dir='/dev') as session:
        root = Path(session)
        frames = root / 'frames'
        frames.mkdir()
        launch = stage_launcher(root, env | {'RC_QA_FRAMES': str(frames)}, timeout)
        # MuOS consumes the app directory from /tmp. Captures use a sibling of
        # /dev/shm so they survive the PortMaster worker’s private mount namespace.
        with tempfile.TemporaryDirectory(prefix='rerac2-qa-app-', dir='/tmp') as app_dir:
            app = Path(app_dir)
            done = root / 'exit-code'
            log = output / 'game.log'
            cmd = ['timeout', '-k', '10', str(timeout + 30), 'env', 'RERAC2_BENCH_CASE=qa',
                   f'RERAC2_BENCH_TREE={candidate_for(stage)}', '/bin/sh', str(launch)]
            wrapper = app / 'mux_launch.sh'
            wrapper.write_text('#!/bin/sh\n' + shlex.join(cmd) + ' >' + shlex.quote(str(log)) + ' 2>&1\n'
                               + 'status=$?\n' + f'echo "$status" >{shlex.quote(str(done))}.tmp\n'
                               + f'mv {shlex.quote(str(done))}.tmp {shlex.quote(str(done))}\nexit "$status"\n')
            wrapper.chmod(0o700)
            state = None
            verified = False
            peak_rss_kib = 0
            try:
                ready = idle_menu(application, content, ack)
                if any(ready[k] != old[k] for k in ('pid', 'parent', 'start', 'exe', 'argv')):
                    raise RuntimeError('MuOS menu changed while preparing QA')
                state = mux.queue(app, act=action, app=application, rom=content)
                mux.acknowledge(ack)
                try:
                    os.kill(old['pid'], signal.SIGTERM)
                except ProcessLookupError:
                    pass
                deadline = time.monotonic() + timeout + 45
                while not done.exists() and time.monotonic() < deadline:
                    if engine := game_process(expected):
                        verified = True
                        try:
                            for line in (engine / 'status').read_text().splitlines():
                                if line.startswith('VmHWM:'):
                                    peak_rss_kib = max(peak_rss_kib, int(line.split()[1]))
                                    break
                        except FileNotFoundError:
                            pass
                    time.sleep(.25)
                status = int(done.read_text()) if done.exists() else 124
                deadline = time.monotonic() + 15
                restored = False
                while time.monotonic() < deadline:
                    now = mux.frontends()
                    if (len(now) == 1 and now[0]['pid'] != old['pid'] and now[0]['parent'] == old['parent']
                            and now[0]['state'] in ('R', 'S') and FOREGROUND.read_text().strip() == 'muxfrontend'):
                        restored = True
                        break
                    time.sleep(.25)
            finally:
                if state is not None:
                    mux.rollback(state, act=action, app=application)
            if not log.exists():
                log.touch()
            shutil.copytree(frames, output / 'frames')
    print(json.dumps({'exit_code': status, 'menu_restored': restored, 'engine_verified': verified,
                      'peak_rss_kib': peak_rss_kib or None,
                      'wall_seconds': round(time.monotonic() - started, 2)} | identity))


def main():
    stage = validate_stage(sys.argv[1])
    match sys.argv[2]:
        case 'mount':
            mount(stage, sys.argv[3])
            print(json.dumps(data_identity()))
        case 'unmount':
            unmount(stage)
        case 'play':
            play(stage, sys.argv[3], int(sys.argv[4]), json.loads(sys.argv[5]))
        case _:
            raise ValueError('Unknown QA device command')


if __name__ == '__main__':
    main()
