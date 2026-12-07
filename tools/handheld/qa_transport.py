"""Control device QA over enrolled SSH, with optional USB transfers for large files."""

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
    if args.mtp_root is not None and (
        not args.mtp_root.startswith('mtp:/') or shutil.which('kioclient') is None
    ):
        raise SystemExit('--mtp-root needs an SD2 MTP URL and KDE kioclient.')

    def remote(*command, input_file=None, output_file=None, timeout=45, attempts=4):
        for attempt in range(attempts):
            try:
                return subprocess.run([*ssh, shlex.join(command)], stdin=input_file, stdout=output_file or subprocess.PIPE,
                                      stderr=subprocess.PIPE, check=True, timeout=timeout).stdout
            except subprocess.CalledProcessError as error:
                # A connection failure occurred before the remote command could run.
                connect_failure = (error.returncode == 255
                                   and (error.stderr or b'').startswith(b'ssh: connect to host '))
                if attempt + 1 == attempts or not connect_failure:
                    raise
                time.sleep(5)

    def copy_mtp(source, destination):
        subprocess.run(['kioclient', '--noninteractive', 'copy', str(source), str(destination)],
                       check=True, capture_output=True, timeout=600)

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
            foreground = remote('cat', '/opt/muos/config/system/foreground_process', timeout=15, attempts=1).decode().strip()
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
    usb_stage = None
    try:
        files = {
            'qa_device.py': HERE / 'qa_device.py',
            'muos_app_run.py': args.handoff_source,
        }
        if args.mtp_root is None:
            files['engine.sqfs'] = args.image
        for name, path in files.items():
            with path.open('rb') as f:
                remote('tee', f'{stage}/{name}', input_file=f, output_file=subprocess.DEVNULL, timeout=600)
        if args.mtp_root is not None:
            location = remote('mktemp', '-d', '/mnt/sdcard/rerac2-qa-transfer-XXXXXXXX').decode().strip()
            if not re.fullmatch(r'/mnt/sdcard/rerac2-qa-transfer-[a-zA-Z0-9]{8}', location):
                raise RuntimeError(f'Unexpected USB staging location {location!r}')
            usb_stage = location
            usb_url = f'{args.mtp_root.rstrip("/")}/{Path(usb_stage).name}'
            copy_mtp(args.image, f'{usb_url}/engine.sqfs')
            remote('mv', f'{usb_stage}/engine.sqfs', f'{stage}/engine.sqfs')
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
                archive = folder / 'device.tar.gz'
                compress = 'set -o pipefail; tar -C "$1" -cf - game.log frames | gzip -1'
                if usb_stage is None:
                    with archive.open('wb') as output:
                        remote('sh', '-c', compress, 'qa-archive', f'{stage}/{name}', output_file=output, timeout=600)
                else:
                    usb_archive = f'{usb_stage}/{name}.tar.gz'
                    remote('sh', '-c', compress + ' > "$2"', 'qa-archive', f'{stage}/{name}', usb_archive, timeout=600)
                    copy_mtp(f'{usb_url}/{name}.tar.gz', archive)
                with tarfile.open(archive) as payload:
                    for item in payload.getmembers():
                        if item.name == 'frames' and item.isdir():
                            continue
                        if not item.isfile() or not re.fullmatch(r'game\.log|frames/level-\d+-tick-\d+\.png', item.name):
                            raise RuntimeError(f'Unexpected QA artifact {item.name}')
                        target = folder / item.name
                        target.parent.mkdir(exist_ok=True)
                        with payload.extractfile(item) as source, target.open('xb') as dest:
                            shutil.copyfileobj(source, dest)
                archive.unlink()
                if not info['menu_restored'] or not info['engine_verified']:
                    raise RuntimeError('Device run missed its engine identity or MuOS return check')
                finish_case(name, folder, info['exit_code'], folder / 'game.log')
                scratch = [f'{stage}/{name}']
                if usb_stage is not None:
                    scratch.append(usb_archive)
                remote('rm', '-rf', '--', *scratch)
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
        if usb_stage is not None:
            try:
                remote('rm', '-rf', '--', usb_stage)
            except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
                print(f'USB scratch cleanup was interrupted at {usb_stage}.', flush=True)
