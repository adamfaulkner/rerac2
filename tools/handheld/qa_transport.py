"""Send a QA build and collect exact device artifacts through the enrolled SSH transport."""

import json
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tarfile
import time

from qa import HERE, begin_case, check_checkpoint_source, file_digest, finish_case, plan_cases, write_identity


def handheld(args):
    args.output.mkdir(parents=True, exist_ok=True)
    digest = file_digest(args.image)
    build_receipt = args.output / 'device-build.json'
    if build_receipt.exists() and json.loads(build_receipt.read_text())['sha256'] != digest:
        raise RuntimeError(f'{args.output} already contains evidence from a different QA image.')
    ssh = [str(args.ssh_command), args.host]

    def remote(*command, input_file=None, output_file=None, timeout=45):
        return subprocess.run([*ssh, shlex.join(command)], stdin=input_file, stdout=output_file or subprocess.PIPE,
                              stderr=subprocess.PIPE, check=True, timeout=timeout).stdout

    pending = []
    for name, level, env, required in plan_cases(args):
        if (args.output / name / 'result.json').exists():
            begin_case(args.output, name, level, env, required, args.ticks, 'handheld')
        else:
            pending.append((name, level, env, required))
    if not pending:
        return

    deadline = time.monotonic() + args.wait_for_device
    while True:
        try:
            foreground = remote('cat', '/opt/muos/config/system/foreground_process', timeout=15).decode().strip()
            if foreground == 'muxfrontend':
                break
            reason = f'MuOS foreground is {foreground}'
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
            reason = (error.stderr or b'').decode(errors='replace').strip() or str(error)
        left = deadline - time.monotonic()
        if left <= 0:
            raise SystemExit(f'Handheld QA is pending. {reason}')
        print(f'Waiting for MuOS. {reason}', flush=True)
        time.sleep(min(left, 30))

    stage = remote('mktemp', '-d', '/tmp/rerac2-qa-XXXXXXXX').decode().strip()
    if not re.fullmatch(r'/tmp/rerac2-qa-[a-zA-Z0-9]{8}', stage):
        raise RuntimeError(f'Unexpected device staging location {stage!r}')
    try:
        files = {
            'qa_device.py': HERE / 'qa_device.py',
            'muos_app_run.py': args.handoff_source,
            'engine.sqfs': args.image,
        }
        for name, path in files.items():
            with path.open('rb') as f:
                remote('tee', f'{stage}/{name}', input_file=f, output_file=subprocess.DEVNULL, timeout=180)
        boot = ('/usr/bin/python3', '-B', f'{stage}/qa_device.py', stage)
        data_identity = json.loads(remote(*boot, 'mount', digest))
        check_checkpoint_source(args.checkpoints_from, data_identity['data_manifest_sha256'])
        write_identity(build_receipt, {'image': str(args.image), 'sha256': digest} | data_identity)
        for name, level, extra, required in pending:
            folder = begin_case(args.output, name, level, extra, required, args.ticks, 'handheld')
            try:
                receipt = remote(*boot, 'play', name, str(args.timeout), (folder / 'case.json').read_text(),
                                 timeout=args.timeout + 80)
                info = json.loads(receipt)
                if info['data_manifest_sha256'] != data_identity['data_manifest_sha256']:
                    raise RuntimeError('The extracted data changed during the QA sweep')
                (folder / 'device.json').write_text(json.dumps(info, indent=2) + '\n')
                with (folder / 'device.tar').open('wb') as output:
                    remote('tar', '-C', f'{stage}/{name}', '-cf', '-', 'game.log', 'frames',
                           output_file=output, timeout=120)
                with tarfile.open(folder / 'device.tar') as payload:
                    for item in payload.getmembers():
                        if item.name == 'frames' and item.isdir():
                            continue
                        if not item.isfile() or not re.fullmatch(r'game\.log|frames/level-\d+-tick-\d+\.png', item.name):
                            raise RuntimeError(f'Unexpected QA artifact {item.name}')
                        target = folder / item.name
                        target.parent.mkdir(exist_ok=True)
                        with payload.extractfile(item) as source, target.open('xb') as dest:
                            shutil.copyfileobj(source, dest)
                (folder / 'device.tar').unlink()
                if not info['menu_restored'] or not info['engine_verified']:
                    raise RuntimeError('Device run missed its engine identity or MuOS return check')
                finish_case(name, folder, info['exit_code'], folder / 'game.log')
                remote('rm', '-rf', '--', f'{stage}/{name}')
            except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
                stderr = (error.stderr or b'').decode(errors='replace')
                (folder / 'transport-error.txt').write_text(stderr or str(error))
                raise RuntimeError(f'Handheld stopped at {name}. {stderr or error}') from error
    except subprocess.CalledProcessError as error:
        raise RuntimeError((error.stderr or b'').decode(errors='replace')) from error
    finally:
        cleanup = [*ssh, shlex.join(['/usr/bin/python3', '-B', f'{stage}/qa_device.py', stage, 'unmount'])]
        try:
            result = subprocess.run(cleanup, check=False, timeout=25)
            if result.returncode == 0:
                remote('rm', '-rf', '--', stage)
            else:
                print(f'Device scratch remains at {stage}. Its mount was not confirmed released.', flush=True)
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
            print(f'Device scratch cleanup was interrupted at {stage}.', flush=True)
