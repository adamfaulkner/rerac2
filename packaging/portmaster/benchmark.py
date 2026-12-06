"""Choose a handheld benchmark route or summarize its captured launcher log."""

import argparse
import json
import math
import sys


# Start sampling camera angles before the warmup ends, including at low FPS.
# Oozla's walk and jump use the inputs from docs/workflows/local-porting.md.
ROUTES = {
    'aranos': (0, '8-40000:rstick 0.55 0'),
    'oozla': (1, '8-40000:rstick 0.55 0,350-405:stick 0 -1,375:press X'),
    'maktar': (2, '8-40000:rstick 0.7 0'),
    'endako': (3, '8-40000:rstick -0.7 0'),
}
WINDOW_SECONDS = 5
SECOND_US = 1_000_000
FPS_TARGET = 30


def environment(name, seconds, audio):
    level, script = ROUTES[name]
    return dict(RC_LEVEL=str(level), RC_SCENES='0', RC_PLAY_SCRIPT=script,
                RC_BENCH_SECONDS=str(seconds), RC_AUDIO=audio,
                RC_SETTINGS_FILE='0', RC_SAVE_DIR='0')


def from_environment(env):
    name = env.get('RERAC2_BENCH_CASE')
    if name is None:
        return None
    if name not in ROUTES:
        raise ValueError(f'Unknown benchmark case {name!r}. Choose from {", ".join(ROUTES)}.')
    seconds = int(env.get('RERAC2_BENCH_SECONDS', '45'))
    audio = env.get('RERAC2_BENCH_AUDIO', '0')
    if seconds not in range(15, 601, WINDOW_SECONDS) or audio not in ('0', '1'):
        raise ValueError('Benchmark seconds must be a multiple of 5 between 15 and 600, and audio must be 0 or 1.')
    return name, seconds, audio


def summarize(log, name, seconds):
    prefix = 'RC_BENCH {'
    samples = [json.loads(line.removeprefix('RC_BENCH ')) for line in log
               if line.startswith(prefix)]
    if len(samples) != 1:
        raise ValueError('Expected exactly one completed RC_BENCH report')
    sample, = samples
    if sample['level'] != ROUTES[name][0] or sample['seconds'] != seconds:
        raise ValueError('Report does not match the requested level and duration')
    if sample['level_changed'] or sample['overflow']:
        raise ValueError('Level changed or the capture buffer filled')
    presents = sample['present_us']
    if (len(presents) < 2 or not 0 <= presents[0] <= presents[-1] < seconds * SECOND_US
            or any(b <= a for a, b in zip(presents, presents[1:]))):
        raise ValueError('Missing presents or invalid EGL timestamps')

    counts = [0] * (seconds // WINDOW_SECONDS)
    for offset in presents:
        counts[offset // (WINDOW_SECONDS * SECOND_US)] += 1
    fps_windows = [n / WINDOW_SECONDS for n in counts]
    # Frame intervals include the short spans bounded by both a start and end
    # present. The window counts include any periods without a present.
    intervals = sorted(b - a for a, b in zip(presents, presents[1:]))

    def percentile(ordered, percent):
        return ordered[math.ceil(len(ordered) * percent / 100) - 1]

    fps = len(presents) / seconds
    fixed_hz = sample['fixed_ticks'] / seconds
    gameplay_hz = sample['gameplay_ticks'] / seconds
    p75 = percentile(intervals, 75)
    p95 = percentile(intervals, 95)
    start_tick = sample.get('start_tick')
    end_tick = sample.get('end_tick')
    input_tick = sample.get('first_input_tick')
    fixed_us = sample.get('fixed_us')
    camera_sweep = sample.get('camera_sweep_rad')
    displacement = sample.get('displacement')
    route_pass = (input_tick == 8 and start_tick is not None and end_tick is not None
                  and end_tick > max(start_tick, 405 if name == 'oozla' else input_tick))
    motion_pass = camera_sweep is not None and math.isfinite(camera_sweep) and camera_sweep >= 0.5
    if name == 'oozla':
        motion_pass = motion_pass and displacement is not None and math.isfinite(displacement) and displacement >= 1
    min_5s_fps = min(fps_windows)
    return dict(case=name, seconds=seconds, presents=len(presents), fps=fps,
                fps_p5=SECOND_US / p95, fps_p25=SECOND_US / p75, fps_windows=fps_windows, min_5s_fps=min_5s_fps,
                frame_ms_p95=p95 / 1000,
                frame_ms_p99=percentile(intervals, 99) / 1000,
                fixed_hz=fixed_hz, gameplay_hz=gameplay_hz,
                fixed_wall_ms_per_tick=fixed_us / 1000 / sample['fixed_ticks'] if fixed_us is not None and sample['fixed_ticks'] else None,
                start_tick=start_tick, end_tick=end_tick, first_input_tick=input_tick, route_pass=route_pass,
                camera_sweep_rad=camera_sweep, displacement=displacement, motion_pass=motion_pass,
                fps_pass=fps >= FPS_TARGET,
                clock_pass=57 <= fixed_hz <= 63 and 57 <= gameplay_hz <= 63)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('case', choices=ROUTES)
    parser.add_argument('seconds', type=int, choices=range(15, 601, WINDOW_SECONDS),
                        metavar='SECONDS')
    parser.add_argument('log', type=argparse.FileType('r'))
    args = parser.parse_args()
    try:
        result = summarize(args.log, args.case, args.seconds)
    except (KeyError, TypeError, ValueError) as error:
        parser.exit(2, f'Invalid benchmark log: {error}\n')
    print(json.dumps(result, indent=2))
    sys.exit(0 if result['fps_pass'] and result['clock_pass'] and result['route_pass'] and result['motion_pass'] else 1)
