#!/usr/bin/env python3
"""Find large transient world changes in dense, stationary QA captures."""

import argparse
import json
import math
from pathlib import Path
import re

from PIL import Image, ImageChops, ImageDraw, ImageStat

SIZE = (640, 480)
TILE = 32
REFERENCE_FRAMES = 5
MIN_FRAMES = 2 * REFERENCE_FRAMES
WINDOW_FRAMES = 30
MAX_TICK_GAP = 4
MAX_EYE_DRIFT = 0.05  # World units from the first camera in the window.
MAX_FORWARD_DRIFT = 0.0025  # Chord between unit vectors, about 0.14 degrees.
STABLE_ERROR = 3
CHANGED_ERROR = 12
MIN_PATCH_TILES = 32  # 10.7% of the full frame.

# Leave out the top HUD and the bottom help prompt.
TILES = {(x, y): (x, y, x + TILE, y + TILE)
         for x in range(16, 624, TILE) for y in range(64, 384, TILE)}
WORLD = (16, 64, 624, 384)
FRAME_NAME = re.compile(r'frame_(\d+)\.png')


def aranos_ladder_view(event):
    x, y, z = event['pos']
    return 245 <= x <= 249 and 231 <= y <= 235 and 99.5 <= z <= 103.2 and event['forward'][1] >= 0.97


def ladder_rungs(image):
    # The first ladder has wide blue-violet strips separated vertically.
    # The centre crop avoids the HUD and the lights on the side walls.
    pixels = image.load()
    rungs, last_row = 0, 0
    for y in range(65, 395):
        if y - last_row < 16:
            continue
        width = sum(b > 140 and b > 1.15 * g and b > 1.18 * r
                    for r, g, b in (pixels[x, y] for x in range(165, 440)))
        if width >= 100:
            rungs += 1
            last_row = y
    return rungs


def array_sky_edge_strength(image):
    # The recorded Array pan looks through this patch of sky, clear of the HUD.
    # Average over stars before measuring the strong edges between adjacent tiles.
    patch = image.crop((215, 84, 624, 192)).resize((18, 5), Image.Resampling.BOX)
    pixels = patch.load()
    edges = sorted(math.dist(pixels[x, y], pixels[x + 1, y]) for y in range(5) for x in range(17))
    return edges[len(edges) * 85 // 100]


def colour_error(difference, bounds):
    return sum(ImageStat.Stat(difference.crop(bounds)).mean) / 3


def largest_patch(cells):
    largest = []
    cells = set(cells)
    while cells:
        stack = [cells.pop()]
        patch = []
        while stack:
            x, y = stack.pop()
            patch.append((x, y))
            for cell in ((x - TILE, y), (x + TILE, y), (x, y - TILE), (x, y + TILE)):
                if cell in cells:
                    cells.remove(cell)
                    stack.append(cell)
        if len(patch) > len(largest):
            largest = patch
    return sorted(largest)


def black_loading(image):
    return max(high for _, high in image.getextrema()) <= 2


def inspect_window(frames):
    """Score already matched 640×480 RGB frames without reading or writing files."""
    if len(frames) < MIN_FRAMES:
        return dict(reason='need at least ten consecutive captures')
    if any(image.size != SIZE or image.mode != 'RGB' for image in frames):
        return dict(reason='expected 640×480 RGB captures')
    tail = frames[-REFERENCE_FRAMES:]
    if any(black_loading(image.crop(WORLD)) for image in tail):
        return dict(reason='no visible reference tail')
    reference_index = len(frames) - REFERENCE_FRAMES + REFERENCE_FRAMES // 2
    reference = frames[reference_index]
    tail_differences = [ImageChops.difference(reference, image) for image in tail if image is not reference]
    stable = {cell: bounds for cell, bounds in TILES.items()
              if all(colour_error(diff, bounds) <= STABLE_ERROR for diff in tail_differences)}
    if len(stable) < len(TILES) // 2:
        return dict(reason='less than half the world tiles have a stable reference')

    visible, peak, leads = 0, 0, []
    for index, image in enumerate(frames[:-REFERENCE_FRAMES]):
        if black_loading(image):
            continue
        visible += 1
        difference = ImageChops.difference(reference, image)
        patch = largest_patch(cell for cell, bounds in stable.items() if colour_error(difference, bounds) > CHANGED_ERROR)
        peak = max(peak, len(patch))
        if len(patch) >= MIN_PATCH_TILES:
            leads.append(dict(index=index, patch_tiles=len(patch), bounds=[stable[cell] for cell in patch]))
    if not visible:
        return dict(reason='no visible frames before the reference tail')
    return dict(reference_index=reference_index, stable_tiles=len(stable), compared_frames=visible,
                largest_patch=peak, leads=leads)


def inspect_paths(captures):
    """Load pairs of a rendered tick or frame number and its PNG path."""
    images = []
    try:
        for _, path in captures:
            with Image.open(path) as image:
                images.append(image.convert('RGB'))
    except OSError as exc:
        return dict(reason=f'capture unreadable: {exc}')
    result = inspect_window(images)
    if 'reason' in result:
        return result
    ref_tick, ref_path = captures[result.pop('reference_index')]
    for lead in result['leads']:
        tick, path = captures[lead.pop('index')]
        lead.update(frame=tick, image=path.name, reference_frame=ref_tick, reference=ref_path.name)
    return result


def pose_vector(value):
    return isinstance(value, (list, tuple)) and len(value) == 3 and all(
        isinstance(x, (int, float)) and math.isfinite(x) for x in value)


def stationary_runs(samples, max_tick_gap=MAX_TICK_GAP):
    run = []
    for sample in samples:
        usable = (sample.get('mode') == 0 and sample.get('ship') is False
                  and not sample.get('screen_transition', False)
                  and isinstance(sample.get('image'), str)
                  and all(isinstance(sample.get(key), int) for key in ('tick', 'level_tick', 'level', 'variant'))
                  and pose_vector(sample.get('eye')) and pose_vector(sample.get('forward'))
                  and 0.99 <= math.hypot(*sample['forward']) <= 1.01)
        if run:
            first, previous = run[0], run[-1]
            same_view = (usable and sample['level'] == first['level'] and sample['variant'] == first['variant']
                         and 0 < sample['tick'] - previous['tick'] <= max_tick_gap
                         and sample['level_tick'] - previous['level_tick'] == sample['tick'] - previous['tick']
                         and sample['image'] != previous['image']
                         and math.dist(sample['eye'], first['eye']) <= MAX_EYE_DRIFT
                         and math.dist(sample['forward'], first['forward']) <= MAX_FORWARD_DRIFT)
            if not same_view:
                yield run
                run = []
        if usable:
            run.append(sample)
    if run:
        yield run


def inspect_samples(samples, frames_dir, max_tick_gap=MAX_TICK_GAP):
    """Return review leads only for dense survey views with a stationary camera."""
    windows = []
    for run in stationary_runs(samples, max_tick_gap):
        # Reuse the reference tail at the start of the next window so it also gets scored.
        for start in range(0, len(run) - MIN_FRAMES + 1, WINDOW_FRAMES - REFERENCE_FRAMES):
            window = run[start:start + WINDOW_FRAMES]
            result = inspect_paths([(s['tick'], frames_dir / s['image']) for s in window])
            windows.append(result)
    checked = [result for result in windows if 'reason' not in result]
    summary = dict(status='checked' if checked else 'skipped', eligible_windows=len(windows),
                   checked_windows=len(checked), largest_patch=max((r['largest_patch'] for r in checked), default=0),
                   leads=[lead for result in checked for lead in result['leads']])
    if not windows:
        summary['reason'] = 'no dense stationary gameplay window'
    elif len(checked) != len(windows):
        summary['skipped_reasons'] = sorted({result['reason'] for result in windows if 'reason' in result})
        if not checked:
            summary['reason'] = 'no eligible window had usable captures and a stable reference'
    return summary


def inspect_fixture(folder, archived_fixed_view=False):
    """Inspect a fixed-view normal gameplay fixture with a consecutive window dump."""
    fixture = folder.parent / 'fixture.json'
    if fixture.is_file():
        try:
            env = json.loads(fixture.read_text())['env']
        except (KeyError, TypeError, ValueError, OSError):
            return dict(reason='fixture does not record an environment')
        if not isinstance(env, dict):
            return dict(reason='fixture does not record an environment')
        if (env.get('RC_PLAY_FLY') != '1' or env.get('RC_SCENES') != '0'
                or env.get('RC_CAPTURE_WINDOW') != '1' or env.get('RC_PLAY_SCRIPT') or env.get('RC_FRONTEND') == '1'):
            return dict(reason='outside the fixed-camera normal gameplay fixture')
        try:
            camera = tuple(float(value) for value in env.get('RC_CAM', '').split(','))
        except (AttributeError, ValueError):
            return dict(reason='fixture does not record a valid camera')
        if len(camera) != 6 or not all(math.isfinite(value) for value in camera) or camera[:3] == camera[3:]:
            return dict(reason='fixture does not record a valid camera')
    elif not archived_fixed_view:
        return dict(reason='no recorded fixed-camera fixture')
    captures = sorted((int(match[1]), path) for path in folder.glob('frame_*.png')
                      if (match := FRAME_NAME.fullmatch(path.name)))
    if len(captures) < MIN_FRAMES or any(b != a + 1 for (a, _), (b, _) in zip(captures, captures[1:])):
        return dict(reason='need at least ten consecutive window frames')
    return inspect_paths(captures)


def save_pair(output, folder, lead):
    with Image.open(folder / lead['image']) as image, Image.open(folder / lead['reference']) as reference:
        width, height = SIZE
        top = 30
        pair = Image.new('RGB', (2 * width, height + top), '#1b2230')
        pair.paste(image, (0, top))
        pair.paste(reference, (width, top))
        draw = ImageDraw.Draw(pair)
        draw.text((12, 8), f'Frame {lead["frame"]}, {lead["patch_tiles"]} connected changed tiles', fill='white')
        draw.text((width + 12, 8), f'Stable reference frame {lead["reference_frame"]}', fill='white')
        for left, y, right, bottom in lead['bounds']:
            draw.rectangle((left, y + top, right - 1, bottom - 1 + top), outline='#ffc061', width=2)
        pair.save(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    parser.add_argument('clips', nargs='+', type=Path, help='fixture directories or their frames directories')
    parser.add_argument('--archived-fixed-view', action='store_true', help='accept archives with a verified fixed view but no fixture file')
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    reports = []
    for clip in args.clips:
        folder = clip / 'frames' if (clip / 'frames').is_dir() else clip
        result = inspect_fixture(folder, args.archived_fixed_view)
        result.update(folder=str(folder), status='skipped' if 'reason' in result else 'checked')
        if 'reason' in result:
            print(f'{folder.parent.name}  skipped ({result["reason"]})')
        else:
            print(f'{folder.parent.name}  {len(result["leads"])} leads, peak {result["largest_patch"]} tiles')
            if result['leads']:
                peak = max(result['leads'], key=lambda lead: lead['patch_tiles'])
                save_pair(args.output / f'{folder.parent.name}-peak.png', folder, peak)
        reports.append(result)
    (args.output / 'metrics.json').write_text(json.dumps(reports, indent=2) + '\n')


if __name__ == '__main__':
    main()
