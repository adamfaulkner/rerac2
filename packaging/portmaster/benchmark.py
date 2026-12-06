"""Choose a handheld benchmark route or summarize its captured launcher log."""

import argparse
import json
import math
import sys


# Start sampling camera angles before the warmup ends, including at low FPS.
# Oozla's walk and jump use the inputs from docs/workflows/local-porting.md.
# Yeedil's dock camera has travel stops, so reverse the sweep every 150 ticks.
YEEDIL_SWEEP = ','.join(f'{tick}-{tick + 149}:rstick {0.55 * (-1 if tick // 150 % 2 else 1)} 0'
                        for tick in range(8, 40000, 150))
ROUTES = {
    'aranos': (0, '8-40000:rstick 0.55 0'),
    'oozla': (1, '8-40000:rstick 0.55 0,350-405:stick 0 -1,375:press X'),
    'maktar': (2, '8-40000:rstick 0.7 0'),
    'endako': (3, '8-40000:rstick -0.7 0'),
    'thugs': (0, ''),
    'aranos-oozla': (0, '80-145:stick 0 -1'),
    'wupash': (25, '8-40000:stick 0.75 0,90-360:press X,480-720:press X'),
    'snivelak': (16, '8-40000:rstick 0.55 0'),
    'yeedil': (20, YEEDIL_SWEEP),
}
ROUTE_ENVIRONMENT = {
    'thugs': dict(RC_BENCH_ROUTE='cinematic', RC_SCENES='1',
                  RC_HERO_AT='174.72095,374.10977,120.38,0'),
    'aranos-oozla': dict(RC_BENCH_ROUTE='transition',
                         RC_HERO_AT='265.14,432,129.75,1.5707964'),
    'wupash': dict(RC_BENCH_ROUTE='space'),
    # Start the sweeps on stable ground near the landing pads.
    'snivelak': dict(RC_HERO_AT='349.85,291.02,106,0.82'),
    'yeedil': dict(RC_HERO_AT='498.49,187.04,101.64,2.85'),
}
COMPLETE_ROUTE_SECONDS = {'thugs': 30, 'aranos-oozla': 30}
WINDOW_SECONDS = 5
SECOND_US = 1_000_000
FPS_TARGET = 30


def environment(name, seconds, audio):
    level, script = ROUTES[name]
    return dict(RC_LEVEL=str(level), RC_SCENES='0', RC_PLAY_SCRIPT=script,
                RC_BENCH_SECONDS=str(seconds), RC_AUDIO=audio,
                RC_SETTINGS_FILE='0', RC_SAVE_DIR='0') | ROUTE_ENVIRONMENT.get(name, {})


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
    if seconds < COMPLETE_ROUTE_SECONDS.get(name, 15):
        raise ValueError(f'{name} needs at least {COMPLETE_ROUTE_SECONDS[name]} seconds.')
    return name, seconds, audio


def report(log, prefix):
    reports = [json.loads(line.removeprefix(prefix + ' ')) for line in log
               if line.startswith(prefix + ' {')]
    if len(reports) != 1:
        raise ValueError(f'Expected exactly one completed {prefix} report')
    return reports[0]


def valid_timestamps(items, end):
    return (len(items) >= 2 and 0 <= items[0] < items[-1] < end
            and all(a < b for a, b in zip(items, items[1:])))


def percentile(ordered, percent):
    return ordered[math.ceil(len(ordered) * percent / 100) - 1]


def gap_summary(presents, start, end):
    spans = [(a, b, min(b, end) - max(a, start))
             for a, b in zip(presents, presents[1:]) if a < end and b > start]
    longest = max(spans, key=lambda gap: gap[2], default=(start, end, end - start))
    return dict(max_gap_ms=longest[2] / 1000, longest_gap_start_ms=max(longest[0], start) / 1000,
                gaps_over_50_ms=sum(length > 50_000 for _, _, length in spans),
                gaps_over_100_ms=sum(length > 100_000 for _, _, length in spans),
                gaps_over_250_ms=sum(length > 250_000 for _, _, length in spans))


def summarize(log, name, seconds):
    log = list(log)
    sample = report(log, 'RC_BENCH')
    if sample['level'] != ROUTES[name][0] or sample['seconds'] != seconds:
        raise ValueError('Report does not match the requested level and duration')
    transition = name == 'aranos-oozla'
    if sample['overflow'] or (sample['level_changed'] and not transition):
        raise ValueError('The level changed unexpectedly or the capture buffer filled')
    presents = sample['present_us']
    end_us = seconds * SECOND_US
    if not valid_timestamps(presents, end_us):
        raise ValueError('Missing presents or invalid EGL timestamps')

    counts = [0] * (seconds // WINDOW_SECONDS)
    for offset in presents:
        counts[offset // (WINDOW_SECONDS * SECOND_US)] += 1
    fps_windows = [n / WINDOW_SECONDS for n in counts]
    # Frame intervals include the short spans bounded by both a start and end
    # present. The window counts include any periods without a present.
    intervals = sorted(b - a for a, b in zip(presents, presents[1:]))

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
    result = dict(case=name, seconds=seconds, presents=len(presents), fps=fps,
                fps_p5=SECOND_US / p95, fps_p25=SECOND_US / p75, fps_windows=fps_windows, min_5s_fps=min_5s_fps,
                frame_ms_p95=p95 / 1000,
                frame_ms_p99=percentile(intervals, 99) / 1000,
                fixed_hz=fixed_hz, gameplay_hz=gameplay_hz,
                fixed_wall_ms_per_tick=fixed_us / 1000 / sample['fixed_ticks'] if fixed_us is not None and sample['fixed_ticks'] else None,
                start_tick=start_tick, end_tick=end_tick, first_input_tick=input_tick, route_pass=route_pass,
                camera_sweep_rad=camera_sweep, displacement=displacement, motion_pass=motion_pass,
                fps_pass=fps >= FPS_TARGET,
                clock_pass=57 <= fixed_hz <= 63 and 57 <= gameplay_hz <= 63)
    result.update(gap_summary([0, *presents, end_us], 0, end_us))
    if name == 'thugs':
        summarize_movie(log, result, presents, end_us)
    elif transition:
        summarize_transition(log, result, presents, end_us, sample['level_changed'])
    elif name == 'wupash':
        space = report(log, 'RC_BENCH_SPACE')
        result['space'] = space
        result['route_pass'] = route_pass and space['ship_ticks'] >= sample['fixed_ticks'] * 0.9
        result['motion_pass'] = math.isfinite(space['displacement']) and space['displacement'] >= 10
    return result


def milestones(log, end_us):
    events = {}
    for line in log:
        if line.startswith('RC_BENCH_EVENT '):
            _, offset, name, value = line.split()
            offset = int(offset)
            if not 0 <= offset < end_us:
                raise ValueError('Route milestone outside the measurement window')
            events.setdefault(name, []).append((offset, int(value)))
    return events


def summarize_movie(log, result, presents, end_us):
    movie = report(log, 'RC_BENCH_MOVIE')
    events = milestones(log, end_us)
    begin = events.get('movie_begin', [])
    end = events.get('movie_end', [])
    frame_rate = events.get('movie_millifps', [])
    pictures = movie.pop('present_us')
    if (not valid_timestamps(pictures, end_us) or not set(pictures).issubset(presents)
            or movie['received'] < len(pictures)):
        raise ValueError('Missing movie pictures or invalid movie present timestamps')
    route_pass = (len(begin) == len(end) == len(frame_rate) == 1
                  and begin[0][1] == end[0][1] == 0x16 and not events.get('movie_skip')
                  and not any(line.startswith('front end: movie 0x16:') for line in log)
                  and begin[0][0] <= pictures[0] <= pictures[-1] <= end[0][0] < end_us)
    nominal = frame_rate[0][1] / 1000 if len(frame_rate) == 1 else 0
    elapsed = pictures[-1] - pictures[0]
    picture_fps = (len(pictures) - 1) * SECOND_US / elapsed
    intervals = sorted(b - a for a, b in zip(pictures, pictures[1:]))
    movie.update(gap_summary(pictures, pictures[0], pictures[-1]))
    movie.update(pictures=len(pictures), picture_fps=picture_fps, nominal_fps=nominal,
                 picture_ms_p95=percentile(intervals, 95) / 1000,
                 picture_ms_p99=percentile(intervals, 99) / 1000,
                 first_picture_ms=pictures[0] / 1000, last_picture_ms=pictures[-1] / 1000,
                 unpresented_pictures=movie['received'] - len(pictures),
                 play_hz=(movie['play_ticks'] - 1) * SECOND_US / elapsed,
                 events=events)
    if route_pass:
        movie['open_to_picture_ms'] = (pictures[0] - begin[0][0]) / 1000
    for counter in ('underruns', 'dropped'):
        start_audio = events.get('audio_start_' + counter, [])
        end_audio = events.get('audio_end_' + counter, [])
        movie['audio_' + counter] = (end_audio[0][1] - start_audio[0][1]
                                     if len(start_audio) == len(end_audio) == 1 else None)
    audio_pass = (not movie['audio_requested'] or (movie['pcm_frames'] > 0
                  and movie['audio_underruns'] == movie['audio_dropped'] == 0))
    result.update(movie=movie, route_pass=route_pass, motion_pass=True,
                  fps_pass=nominal > 0 and picture_fps >= nominal * 0.95 and movie['max_gap_ms'] <= 100,
                  clock_pass=57 <= movie['play_hz'] <= 63 and audio_pass)


def summarize_transition(log, result, presents, end_us, level_changed):
    transition = report(log, 'RC_BENCH_TRANSITION')
    events = milestones(log, end_us)
    names = ('level_request', 'level_ready', 'level_swap_begin', 'level_swap_end', 'destination_play')
    stages = [events.get(name, []) for name in names]
    route_pass = (level_changed and transition['end_level'] == 1 and transition['level_changes'] == 1
                  and transition['destination_play_ticks'] >= 60 and result['first_input_tick'] == 80
                  and all(len(stage) == 1 and stage[0][1] == 1 for stage in stages))
    transition['events'] = events
    if route_pass:
        request, ready, swap, loaded, play = (stage[0][0] for stage in stages)
        route_pass = 0 <= request <= ready <= swap <= loaded <= play < end_us
        if route_pass:
            transition.update(request_to_play_ms=(play - request) / 1000,
                              background_load_ms=(ready - request) / 1000,
                              overlay_swap_ms=(loaded - swap) / 1000,
                              arrival_ms=(play - loaded) / 1000)
            for phase, start, end in (('departure', request, swap), ('overlay_swap', swap, loaded),
                                      ('arrival', loaded, play), ('destination_gameplay', play, end_us)):
                summary = gap_summary([0, *presents, end_us], start, end)
                n = sum(start <= ts < end for ts in presents)
                summary.update(seconds=(end - start) / SECOND_US, presents=n,
                               fps=n * SECOND_US / (end - start) if end > start else None)
                transition[phase] = summary
    displacement = result['displacement']
    result.update(transition=transition, route_pass=route_pass, fps_pass=None, clock_pass=None,
                  motion_pass=displacement is not None and math.isfinite(displacement) and displacement >= 1)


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
    route_passed = result['route_pass'] and result['motion_pass']
    quality_passed = result['fps_pass'] and result['clock_pass']
    sys.exit(0 if route_passed and (args.case == 'aranos-oozla' or quality_passed) else 1)
