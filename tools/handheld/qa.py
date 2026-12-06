#!/usr/bin/env python3
"""Run or inspect immortal exploration cases for the RG40XX H profile."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
EVENT = 'RC_QA '
LEVELS = range(27)

# Each level starts from its authored entry. Additional branches use normal pad
# input from reproducible checkpoints, including encounters far from the entry.
BRANCHES = {
    'aranos-travel': (0, {'RC_SCENES': '0', 'RC_HERO_AT': '265.14,432,129.75,1.5707964',
                          'RC_PLAY_SCRIPT': '80-145:stick 0 -1'}, {0, 1}),
    'oozla-swamp': (1, {'RC_HERO_AT': '229.1,476.5,108.8,0',
                         'RC_QA_WAYPOINTS': '229.7,478.5,108;238,466,116'}, {1}),
    'oozla-ambush': (1, {'RC_SCENES': '0', 'RC_HERO_AT': '263,502,109,0.61', 'RC_GIVE_ITEMS': '42', 'RC_QA_CAPTURE_EVERY': '45',
                          'RC_PLAY_SCRIPT': '20:press TRIANGLE,45:press CIRCLE,110:press CIRCLE,180:press CIRCLE,205-400:rstick 0.64 0'}, {1}),
}

# Match the device's render workload in the local GLES lane. The handheld
# uses its PortMaster profile directly.
PROFILE_ON = (
    'GL_VERTEX_DATA_TEXTURES FAST_TERRAIN COARSE_TIES FAST_EFFECTS FAST_HUD '
    'DIRECT_PRESENT DIRECT_VIEW MAIN_SINGLE_THREAD TERRAIN_ATLAS TERRAIN_CPU_SELECTION '
    'PROP_BATCHES MOBY_ATLAS FAST_SHRUBS RETAIN_HUD DEFER_PLACED REDUCED_DETAIL FAST_ACTORS '
    'SHORT_PROPS COARSE_ACTOR_FADES FAST_WORLD_MIPS FAST_WORLD_COLOUR WORLD_CUTOUTS '
    'ENDAKO_PROP_DISTANCE DORMANT_MESHES SPARSE_RECORDS'
).split()
PROFILE_OFF = 'MSAA SHADOWS MOBY_METAL MOBY_GLOW SWAY'.split()
LOG_FAILURE = re.compile(r'panicked at|Validation Error|GL_INVALID_|[Dd]evice (?:[Ll]ost|is lost)|out of memory')


def cases(selection, branches, gameplay_only=False):
    levels = set()
    for token in selection.split(','):
        first, dash, last = token.partition('-')
        low, high = int(first), int(last) if dash else int(first)
        if not (low in LEVELS and high in LEVELS and low <= high):
            raise ValueError(f'Invalid level range {token}')
        levels.update(range(low, high + 1))
    for level in sorted(levels):
        yield f'level-{level:02d}', level, {'RC_SCENES': '0'} if gameplay_only else {}, {level}
    if branches:
        for name, (level, extra, required) in BRANCHES.items():
            if level in levels:
                yield name, level, extra, required


def read_events(path):
    return [json.loads(line[len(EVENT):]) for line in path.read_text(errors='replace').splitlines()
            if line.startswith(EVENT)]


def inspect_case(folder, returncode, log):
    events = read_events(log)
    end = next((event for event in reversed(events) if event['event'] == 'end'), {})
    views = [event for event in events if event['event'] == 'view']
    progress = [event for event in events if event['event'] == 'progress']
    entries = sorted({event['level'] for event in events if event['event'] == 'entry'})
    case = json.loads((folder / 'case.json').read_text())
    required = case['expected_levels']
    frames = folder / 'frames'
    filenames = {path.name for path in frames.glob('*.png')}
    failures = []
    review = []
    fault = next((line.strip() for line in log.read_text(errors='replace').splitlines() if LOG_FAILURE.search(line)), None)
    if returncode or not end:
        failures.append('game exited or timed out before it finished the sweep')
    if fault:
        failures.append('engine or GPU fault in game.log')
    if any(level not in entries for level in required):
        failures.append('expected level entry missing')
    if not end.get('active_ticks') and not any(event['mode'] == 0 for event in views) and not progress:
        failures.append('playable mode was never reached')
    elif end and end.get('cells', 0) < 4 and 'RC_PLAY_SCRIPT' not in case['env']:
        review.append('limited coverage')
    if end.get('recoveries'):
        review.append('fell or encountered a fatal hazard')
    if end.get('stalls'):
        review.append('movement stalled')
    if end.get('waypoints', 0) < end.get('waypoints_total', 0):
        review.append('route did not reach all supplied waypoints')
    if set(event['image'] for event in views) - filenames or not filenames:
        review.append('missing captures')
    result = dict(exit_code=returncode, levels=entries, progress=progress, samples=views, coverage=end,
                  fault=fault, failures=failures, review=review, capture_count=len(filenames))
    (folder / 'result.json').write_text(json.dumps(result, indent=2) + '\n')
    return result


def case_environment(level, extra, ticks):
    return {'RC_LEVEL': str(level), 'RC_SETTINGS_FILE': '0', 'RC_SAVE_DIR': '0',
            'RC_QA_TICKS': str(ticks)} | extra


def local(args):
    if not os.environ.get('WAYLAND_DISPLAY'):
        raise SystemExit('Run local QA inside the checkout’s isolated Wayland display.')
    args.output.mkdir(parents=True, exist_ok=True)
    write_identity(args.output / 'local-build.json', dict(engine=str(args.engine), engine_sha256=file_digest(args.engine),
        data=str(args.data), data_manifest_sha256=file_digest(args.data / 'extract-info.json'),
        frame_exact=args.frame_exact, ticks_per_frame=args.ticks_per_frame if args.frame_exact else None))
    profile = {f'RC_{k}': '1' for k in PROFILE_ON} | {f'RC_{k}': '0' for k in PROFILE_OFF}
    profile.update(WGPU_BACKEND='gl', MESA_GL_VERSION_OVERRIDE='3.2', MESA_GLES_VERSION_OVERRIDE='3.1',
                   RC_AUDIO='0', RC_GFX_PRESET='original', RC_GFX_HUD='high', RC_THREADS='1',
                   WGPU_GLES_FRAMEBUFFER_REUSE='1', WGPU_GLES_SKIP_EMPTY='1', WGPU_GLES_CPU_STAGING='1',
                   RC_DETERMINISTIC='1' if args.frame_exact else '0', RC_DUMP_TICKS=str(args.ticks_per_frame),
                   RC_WINDOW_SIZE='640x480')
    libdir = subprocess.check_output(['rustc', '--print', 'target-libdir'], text=True).strip()
    profile['LD_LIBRARY_PATH'] = str(args.engine.parent / 'deps') + ':' + libdir
    env = {k: v for k, v in os.environ.items() if not k.startswith(('RC_', 'RERAC2_', 'WGPU_'))}
    for name, level, extra, required in cases(args.levels, args.branches, args.gameplay_only):
        folder = begin_case(args.output, name, level, extra, required, args.ticks, 'local')
        if folder is None:
            continue
        overrides = case_environment(level, extra, args.ticks)
        log = folder / 'game.log'
        argv = [str(args.engine), '--data-dir', str(args.data)]
        with log.open('w') as out:
            try:
                status = subprocess.run(argv, env=env | profile | overrides | {'RC_QA_FRAMES': str(folder / 'frames')},
                                        stdout=out, stderr=subprocess.STDOUT, timeout=args.timeout).returncode
            except subprocess.TimeoutExpired:
                status = 124
        finish_case(name, folder, status, log)


def begin_case(output, name, level, extra, required, ticks, backend):
    folder = output / name
    config = dict(name=name, level=level, expected_levels=sorted(required), env=case_environment(level, extra, ticks),
                  backend=backend)
    if (folder / 'result.json').exists():
        if json.loads((folder / 'case.json').read_text()) != config:
            raise RuntimeError(f'{folder} contains results for different inputs. Choose a new run directory.')
        return None
    if folder.exists():
        archive = output / '.attempts'
        archive.mkdir(exist_ok=True)
        folder.rename(archive / f'{name}-{time.time_ns()}')
    folder.mkdir()
    (folder / 'case.json').write_text(json.dumps(config, indent=2) + '\n')
    return folder


def file_digest(path):
    with path.open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def write_identity(path, identity):
    if path.exists():
        if json.loads(path.read_text()) != identity:
            raise RuntimeError(f'{path.parent} already contains evidence from a different build or data set.')
    else:
        with path.open('x') as out:
            json.dump(identity, out, indent=2)
            out.write('\n')


def finish_case(name, folder, status, log):
    result = inspect_case(folder, status, log)
    print(f'{name}  {result["coverage"].get("cells", 0)} cells  '
          f'{result["capture_count"]} frames  ' +
          ', '.join(result['failures'] + result['review'] or ['ready for visual review']), flush=True)


def report(args):
    from PIL import Image, ImageDraw, ImageOps, ImageStat

    rows, overview = [], []
    for path in sorted(args.output.glob('*/result.json')):
        case = path.parent
        result = json.loads(path.read_text())
        profiles = {}
        tiles = []
        for event in result['samples']:
            file = case / 'frames' / event['image']
            if not file.exists() or event['image'] in profiles:
                continue
            with Image.open(file) as image:
                rgb = image.convert('RGB')
                if rgb.size != (640, 480):
                    raise ValueError(f'Expected 640×480 in {file}, got {rgb.size}')
                world = rgb.crop((48, 92, rgb.width - 48, rgb.height - 85))
                luminance = ImageStat.Stat(ImageOps.grayscale(world))
                spread = round(luminance.stddev[0], 1)
                mean = round(luminance.mean[0], 1)
                # Mark possible blank output only during gameplay; fades and movies need visual review.
                pink = sum(r > 223 and b > 204 and g < 60 for r, g, b in world.resize((108, 60)).getdata())
                profiles[event['image']] = dict(mean=mean, spread=spread, magenta_samples=pink,
                    suspect=event['mode'] == 0 and (spread < 3 or pink > 24))
                preview = ImageOps.contain(rgb, (280, 210))
                tiles.append((preview, event, profiles[event['image']]))
        for offset in range(0, len(tiles), 15):
            page = Image.new('RGB', (900, 5 * 248), '#181b22')
            draw = ImageDraw.Draw(page)
            for i, (thumbnail, event, metric) in enumerate(tiles[offset:offset+15]):
                x, y = (i % 3) * 300 + 10, (i // 3) * 248 + 10
                page.paste(thumbnail, (x, y))
                xyz = ', '.join(f'{v:.1f}' for v in event['pos'])
                color = '#ffb98a' if metric['suspect'] else '#e5e9f4'
                draw.text((x, y + 213), f'L{event["level"]:02}  tick {event["tick"]}  ({xyz})', fill=color)
                draw.text((x, y + 228), f'mode {event["mode"]}   luma {metric["mean"]}   spread {metric["spread"]}', fill=color)
            page.save(case / f'views-{offset // 15 + 1:02d}.png')
        if tiles:
            representative = [tile for tile in tiles if tile[1]['mode'] == 0] or tiles
            overview.append((case.name, representative[0], representative[-1]))
        (case / 'image-metrics.json').write_text(json.dumps(profiles, indent=2) + '\n')
        suspects = sum(item['suspect'] for item in profiles.values())
        rows.append(dict(case=case.name, cells=result['coverage'].get('cells', 0), frames=len(tiles),
                         suspects=suspects, failures=result['failures'], review=result['review']))
    (args.output / 'summary.json').write_text(json.dumps(rows, indent=2) + '\n')
    for offset in range(0, len(overview), 9):
        page = Image.new('RGB', (1320, 3 * 190), '#181b22')
        draw = ImageDraw.Draw(page)
        for i, (name, first, last) in enumerate(overview[offset:offset+9]):
            x, y = (i % 3) * 440 + 6, (i // 3) * 190 + 4
            for j, (preview, event, _) in enumerate((first, last)):
                page.paste(ImageOps.contain(preview, (210, 158)), (x + j * 216, y + 16))
                draw.text((x + j * 216, y + 175), f'tick {event["tick"]}', fill='#bbc7d7')
            draw.text((x, y), name, fill='#e5e9f4')
        page.save(args.output / f'overview-{offset // 9 + 1:02d}.png')
    for row in rows:
        print(f'{row["case"]}  {row["cells"]} cells  {row["frames"]} views  {row["suspects"]} flagged images  '
              + ', '.join(row['failures'] + row['review']))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='task', required=True)
    for command in ('local', 'handheld', 'report'):
        mode = sub.add_parser(command)
        mode.add_argument('output', type=lambda p: Path(p).resolve())
        if command != 'report':
            mode.add_argument('--levels', default='0-26')
            mode.add_argument('--ticks', type=int, default=5400)
            mode.add_argument('--branches', action='store_true')
            mode.add_argument('--gameplay-only', action='store_true', help='skip story scenes in level-entry cases')
            mode.add_argument('--timeout', type=int, default=300)
        if command == 'local':
            mode.add_argument('--engine', type=lambda p: Path(p).resolve(strict=True), default=ROOT / 'target/debug/rerac2')
            mode.add_argument('--data', type=lambda p: Path(p).resolve(strict=True), required=True)
            mode.add_argument('--frame-exact', action='store_true')
            mode.add_argument('--ticks-per-frame', type=int, choices=range(1, 5), default=4)
        if command == 'handheld':
            mode.add_argument('--image', type=lambda p: Path(p).resolve(strict=True), required=True)
            mode.add_argument('--ssh-command', type=lambda p: Path(p).resolve(strict=True), required=True)
            mode.add_argument('--host', default='muos')
            mode.add_argument('--handoff-source', type=lambda p: Path(p).resolve(strict=True), required=True)
            mode.add_argument('--wait-for-device', type=int, default=0, metavar='SECONDS')
    args = parser.parse_args()
    if args.task == 'handheld':
        from qa_transport import handheld
        handheld(args)
    else:
        {'local': local, 'report': report}[args.task](args)


if __name__ == '__main__':
    main()
