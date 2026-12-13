#!/usr/bin/env python3
"""Run or inspect immortal exploration cases for the RG40XX H profile."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import math
import os
from pathlib import Path
import re
import subprocess
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
EVENT = 'RC_QA '
LEVELS = range(27)
DEFAULT_ENTRY_TICKS = 6500
STATIONARY_ENTRY_TICKS = 120

OOZLA_FIRST_DYNAMO_LIFT = """
    pad 70:stick 0 0;
    walk 327.8 571.75 110;
    walk 329.2 568.3 110;
    pad 0-6:press CIRCLE,25:stick 0 0;
    walk 331.65 566.98 110.24;
    walk 331.68 566.98 113.8;
    walk 335 567.25 114.09375;
    walk 337.5 570 114
"""

OOZLA_DYNAMO_PICKUP = """\
    walk 276.65 532.0 108.7;
    jump 276.9 537.3 109 1.55;
    walk 276.8 540 109;
    walk 278.5 540.55 109;
    walk 280.93 544.77 109;
    pad 0-9:stick 0 -0.65,12-832:press CIRCLE,912:stick 0 0;
    walk 280.91 546.32 109;
    jump 280.8 551.85 108.8 1.55;
    walk 281.30 552.49 108.8;
    jump 285.15 555.75 108.8 1.55;
    walk 285.95 556.65 108.88;
    jump 290.12 560.4 109 1.55;
    walk 295.0 560.35 109;
    pad 0-115:press CIRCLE,125:stick 0 0;
    walk 298.5 560.5 109;
    pad 0-115:press CIRCLE,125:stick 0 0;
    walk 305.7 565.1 109;
    walk 310.15 565.0 109;
    jump 315.0 566.1 110.0 1.5;
    walk 317.2 569.2 110;
    walk 318.3 571.9 110;
    pad 0-27:stick 0 -0.65,300:stick 0 0"""

# The scientist’s bank through both bridge chains, the flower fight, and the Dynamo lift.
OOZLA_SWAMP_ROUTE = """
    walk 234.5 475.3 109.03;
    jump 239.85 478.5 109.05 1.85;
    walk 241.38 478.75 109.0;
    jump 245.85 481.15 109.15 1.5;
    walk 247.55 481.59 108.96;
    jump 253.7 484.60 109.03 2.0;
    walk 259.8 487.85 109.03;
    walk 266.5 486.5 109.03;
    walk 270.35 483.13 109.03;
    jump 274.67 480.53 108.5 1.75;
    walk 275.7 481.65 108.5;
    jump 280.54 482.04 108.5 1.65;
    walk 282.23 482.30 108.54;
    jump 287.7 481.7 108.67 1.4;
    walk 290.39 481.05 108.64;
    jump 296.0 479.07 109.0 1.55;
    walk 297.1 478.68 109;
    walk 297.8 474.2 109;
    walk 298.6 470.3 109;
    walk 299.64 465.72 109;
    walk 304.5 461.2 109;
    walk 312 459.5 109;
    walk 320 458.5 109;
    walk 325.53 456.90 109;
    jump 328.6 461.55 109 1.6;
    walk 331.64 470.35 108.78;
    jump 333.65 475.6 108.8 1.5;
    walk 339.1 484.5 108.88;
    jump 340.9 489.8 108.82 1.45;
    walk 338.3 499.5 108.85;
    jump 333.87 502.93 108.96 1.35;
    walk 333.50 503.30 108.95;
    jump 330.8 505.8 111.95 1.45;
    walk 329.39 507.21 111.95;
    jump 325.89 509.93 111.95 1.35;
    walk 322.5 512.5 111.07;
    walk 320.64 514.02 110.4;
    walk 314.5 517 109.15;
    walk 306.5 518 109;
    walk 298.5 518.7 109;
    walk 297 520 109;
    jump 292.4 522.1 108.7 1.45;
    walk 291.46 522.66 108.60;
    jump 286.8 523.85 108.6 1.65;
    walk 285.45 523.55 108.7;
    jump 280.72 524.4 108.6 1.45;
    walk 279.03 526.08 108.59;
    jump 276.75 531.0 108.6 1.4;
""" + OOZLA_DYNAMO_PICKUP + ";\n" + OOZLA_FIRST_DYNAMO_LIFT

OOZLA_DYNAMO_GATES_ROUTE = OOZLA_FIRST_DYNAMO_LIFT + """;
    walk 335.5 572.2 113.98;
    walk 335 578 113.98;
    walk 336.5 581 113.98;
    walk 341 581 114;
    walk 346.7 580.5 114;
    walk 348.8 575 114;
    walk 352.6 571.3 114;
    walk 354.44 569.91 114.3;
    pad 0-6:press CIRCLE,25:stick 0 0;
    walk 354.70 567.29 114.42;
    walk 354.70 567.29 118.1;
    pad 0-6:press CIRCLE,27:stick 0 0;
    walk 355.95 567.61 118.46;
    jump 360.4 569.15 118.0 1.45;
    pad 435:stick 0 0;
    walk 358.7 586.4 118.55;
    jump 358.7 589.2 117.95 1.55;
    walk 358.7 591 117.95;
    walk 359.3 596 117.95;
    walk 359.75 601.5 117.95;
    walk 360.7 604 117.95;
    pad 0-58:rstick 1 0,70-76:press CIRCLE,185:stick 0 0;
    walk 362.9 604.4 118.06;
    walk 366.3 604.7 117.98;
    walk 369.6 604.7 117.98;
    pad 0-6:press CIRCLE,34:stick 0 0;
    walk 372.0 604.7 117.50;
    jump 375.83 602.9 117.8 1.55;
    walk 375.83 601.8 117.8;
    walk 375.83 599.25 117.8;
    pad 0-56:rstick -1 0,68-74:press CIRCLE,89:stick 0 0;
    jump 379.0 598.65 118.54 1.6;
    walk 382.7 598.65 118.54;
    walk 386.0 598.8 118.5;
    walk 388.4 599.7 119
"""

def read_route(path, parents=()):
    path = path.resolve()
    if path in parents:
        raise ValueError(f'Circular route include at {path}')
    parts = []
    pending = []
    for raw in path.read_text().splitlines():
        line = raw.split('#', 1)[0].strip()
        if line.startswith('include '):
            parts.append('\n'.join(pending).strip().rstrip(';'))
            pending.clear()
            parts.append(read_route(path.parent / line.removeprefix('include ').strip(), (*parents, path)))
        elif line:
            pending.append(line)
    parts.append('\n'.join(pending).strip().rstrip(';'))
    return ';\n'.join(part for part in parts if part)


# The prison objectives and arrival scene precede Ratchet's return to control.
ARANOS_PRISON_PROGRESS = 'mission=3,mission=7,mission=8,mission=9,mission=10,scene=122,flag=41'

FELTZIN_ASSAULT_ROUTE = (
    'wait feltzin-playable 2400 playable 5;'
    'pad 0-4:press CROSS,30-34:press CROSS,75:stick 0 0;'
    'engage feltzin-assault-victory 19000 planet 6'
)

DAMOSEL_MOON_LAUNCH = (
    'wait damosel-pad-approach 2800 playable 18;'
    'walk 508.299 189.926 109.241;'
    'pad 8:press TRIANGLE,9:stick 0 0;'
    'wait damosel-launch-scene 1500 scene 146;'
    'wait damosel-moon-arrival 9000 playable 23'
)

# Each level starts from its authored entry. Additional branches use normal pad
# input from reproducible checkpoints, including encounters far from the entry.
BRANCHES = {
    'aranos-opening-ladder': (0, {
        'RC_QA_TICKS': '5400', 'RC_QA_CAPTURE_FROM': '1700', 'RC_QA_CAPTURE_EVERY': '36',
        'RC_QA_ROUTE': """
            walk 247 202.9 50.25;
            walk 247 202.9 100;
            walk 246.97 208.79 100.08;
            walk 247 231 100;
            pad 0-132:press CIRCLE,135-193:stick 0 -1,170-181:press CROSS,189-199:press CROSS,194-245:stick 0 -1,260:stick 0 0;
            walk 247 242 105.5;
            walk 247 247 105.5;
            walk 237 246.7 105.5;
            walk 232 247 105.5;
            pad 0-24:press TRIANGLE,8-21:stick 0.73 -0.73,40-48:press CIRCLE,96-101:press CIRCLE,154:stick 0 0;
            walk 227 247 105.5;
            walk 217 247 105.5;
            pad 20-26:press CIRCLE,75:stick 0 0;
            walk 209 247 105.5;
            walk 198 247 106;
            walk 186 247 106;
            walk 186 264 106;
            pad 8-14:press CIRCLE,60-66:press CIRCLE,117:stick 0 0;
            walk 186 272 106;
            pad 0-6:press CIRCLE,54-60:press CIRCLE,111:stick 0 0;
            walk 186 285 106;
            walk 186 299 106;
            walk 186 312 106.4;
            walk 186 312 126;
            walk 190 316 126;
            walk 198 324 126;
            pad 0-6:press CIRCLE,85:stick 0 0;
            walk 203 326 126;
            walk 202.99 332.2 126
        """,
    }, {0}),
    'aranos-travel': (0, {'RC_SCENES': '0', 'RC_HERO_AT': '265.14,432,129.75,1.5707964', 'RC_QA_TICKS': '900',
                          'RC_PLAY_SCRIPT': '80-145:stick 0 -1'}, {0, 1}),
    'oozla-swamp': (1, {
        'RC_SCENES': '0', 'RC_HERO_AT': '233,467,109.03125,1.5707964',
        'RC_PLAY_SCRIPT': '113-208:stick 0 -1,121-127:press CROSS,137-143:press CROSS,180-315:press CIRCLE',
        'RC_QA_WAYPOINTS': '233,473.8,109.03125',
        'RC_QA_ROUTE': OOZLA_SWAMP_ROUTE,
        'RC_QA_CAPTURE_EVERY': '36', 'RC_QA_TICKS': '6500',
        'RC_MOBY_TRACE': '0b1a,0b07,0a95,0cb5,0936', 'RC_MOBY_TRACE_EVERY': '3', 'RC_MOBY_PV': '50',
    }, {1}),
    'oozla-dynamo': (1, {
        'RC_SCENES': '0', 'RC_HERO_AT': '276.56473,531.43036,109.04689,1.5707964',
        'RC_QA_ROUTE': OOZLA_DYNAMO_PICKUP,
        'RC_QA_CAPTURE_EVERY': '36', 'RC_QA_TICKS': '3100',
        'RC_MOBY_TRACE': '0a95', 'RC_MOBY_TRACE_EVERY': '3',
    }, {1}),
    'oozla-dynamo-gates': (1, {
        'RC_SCENES': '0', 'RC_HERO_AT': '319.5,574,110,0.61',
        'RC_QA_ROUTE': OOZLA_DYNAMO_GATES_ROUTE,
        'RC_QA_TICKS': '2750', 'RC_QA_CAPTURE_EVERY': '32',
        'RC_MOBY_TRACE': '0cb5', 'RC_MOBY_TRACE_EVERY': '3',
    }, {1}),
    'oozla-ambush': (1, {'RC_SCENES': '0', 'RC_HERO_AT': '263,502,109,0.61', 'RC_GIVE_ITEMS': '42',
                          'RC_QA_CAPTURE_EVERY': '45', 'RC_QA_TICKS': '550',
                          'RC_MOBY_TRACE': '0b1a', 'RC_MOBY_TRACE_EVERY': '3', 'RC_MOBY_PV': '50',
                          'RC_PLAY_SCRIPT': '20:press TRIANGLE,45:press CIRCLE,110:press CIRCLE,180:press CIRCLE,205-400:rstick 0.64 0'}, {1}),
    'oozla-wrench-repeat': (1, {'RC_SCENES': '0', 'RC_GIVE_ITEMS': '10',
                                'RC_QA_CAPTURE_EVERY': '45', 'RC_QA_TICKS': '520',
                                'RC_MOBY_TRACE': '47', 'RC_MOBY_TRACE_EVERY': '3',
                                'RC_PLAY_SCRIPT': '70-420:press R1,76:press SQUARE,210:press SQUARE,315:press SQUARE'}, {1}),
    'oozla-snapper-staircase': (1, {
        'RC_SCENES': '0', 'RC_HERO_AT': '352.80716,347.04773,108.984375,-2.32',
        'RC_QA_TICKS': '2000', 'RC_QA_CAPTURE_EVERY': '14', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'oozla-snapper-staircase.txt'),
    }, {1}),
    'oozla-tractor-beam-sale': (1, {
        'RC_HERO_AT': '342.9534,344.521,114.625,2.635', 'RC_QA_STARTING_BOLTS': '1200',
        'RC_QA_TICKS': '7500', 'RC_QA_CAPTURE_EVERY': '48', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'oozla-tractor-beam-sale.txt'),
    }, {1}),
    'oozla-tractor-return': (1, {
        'RC_SCENES': '0', 'RC_HERO_AT': '293.15546,350.9211,108.890625,2.659', 'RC_GIVE_ITEMS': '46',
        'RC_QA_TICKS': '4400', 'RC_QA_CAPTURE_EVERY': '20', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'oozla-tractor-return.txt'),
    }, {1}),
    'maktar-dock-lift': (2, {
        'RC_QA_TICKS': '1550', 'RC_QA_CAPTURE_EVERY': '36',
        'RC_QA_ROUTE': """
            walk 500 325 116.65; walk 500 330 114.50; walk 500 337 111.15;
            walk 500 346 109.90; walk 496 359 109.91; walk 486 361 110.0;
            walk 478 366 110.0; walk 471 373 110.0; walk 465 379 110.0;
            walk 457 389 110.0; walk 452.4 397 110.0; walk 452.4 407 110.0;
            walk 452.4 414 110.0; walk 452.4 415.5 110.0;
            walk 452.4 415.5 120.0; walk 452.4 419.5 120.0
        """,
    }, {2}),
    'maktar-west-dock': (2, {
        'RC_QA_TICKS': '3200', 'RC_QA_CAPTURE_EVERY': '100', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'maktar-west-dock.txt'),
    }, {2}),
    'maktar-dock-ledge': (2, {
        'RC_SCENES': '0', 'RC_HERO_AT': '615.78186,714.4229,106.09375,2.98',
        'RC_QA_TICKS': '850', 'RC_QA_CAPTURE_EVERY': '9', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': """
            walk 615.9 713.95 106.09;
            walk 614.65 715.2 106.09;
            pad 0-16:stick -0.70 0.71,17-38:stick -0.55 0.83,0-6:press CROSS,17-23:press CROSS,72:press CROSS,137:press CROSS,210:stick 0 0;
            wait dock-ledge-climbed 120 location 612.9 716.8 109.03 1.65
        """,
    }, {2}),
    'maktar-west-ladder': (2, {
        'RC_SCENES': '0', 'RC_HERO_AT': '615.78186,714.4229,106.09375,2.98',
        'RC_QA_TICKS': '4200', 'RC_QA_CAPTURE_EVERY': '27', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': ';\n'.join(read_route(HERE / 'qa_routes' / name) for name in (
            'maktar-west-ladder.txt', 'maktar-wall-jump.txt',
        )),
    }, {2}),
    'maktar-east-security': (2, {
        'RC_QA_TICKS': '10200', 'RC_QA_CAPTURE_EVERY': '120', 'RC_QA_JOURNEY': '1',
        'RC_GIVE_ITEMS': '42,46',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'maktar-east-security.txt'),
    }, {2}),
    'maktar-jamming-shuttle': (2, {
        'RC_SCENES': '0', 'RC_HERO_AT': '639.9984,416.3013,114.75,-1.5707963',
        'RC_GIVE_ITEMS': '10,42,46', 'RC_QA_TICKS': '7600', 'RC_QA_CAPTURE_EVERY': '80',
        'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'maktar-board-jamming-array.txt'),
    }, {2, 26}),
    'jamming-array-full-mission': (2, {
        'RC_HERO_AT': '639.9984,416.3013,114.75,-1.5707963',
        'RC_GIVE_ITEMS': '10,30,42,46', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '52000', 'RC_QA_CAPTURE_EVERY': '100',
        'RC_QA_JOURNEY': '1', 'RC_SCENES': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'jamming-array-full-mission.txt'),
    }, {2, 26}),
    'maktar-arena-entry': (2, {
        'RC_HERO_AT': '486.32333,698.3526,122.77,-1.02',
        'RC_PLAY_SCRIPT': '25-111:stick 0 -1,117-122:press TRIANGLE',
        'RC_QA_TICKS': '2360', 'RC_QA_CAPTURE_FROM': '2196', 'RC_QA_CAPTURE_EVERY': '2',
        'RC_MOBY_TRACE': '0b59,09ca', 'RC_MOBY_TRACE_EVERY': '3',
    }, {2}),
    'maktar-first-arena': (2, {
        'RC_HERO_AT': '486.32333,698.3526,122.77,-1.02',
        'RC_QA_TICKS': '32800', 'RC_QA_CAPTURE_EVERY': '72', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '0b59,09ca,0b22,0c3b,0c3e', 'RC_MOBY_TRACE_EVERY': '55',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'maktar-first-arena.txt'),
    }, {2}),
    'endako-swingshot': (3, {
        'RC_SCENES': '0', 'RC_HERO_AT': '413.0203,242.74306,160.31555,-2.0408523',
        'RC_QA_TICKS': '1850', 'RC_QA_CAPTURE_EVERY': '12',
        'RC_MOBY_TRACE': '0995', 'RC_MOBY_TRACE_EVERY': '3',
        'RC_PLAY_SCRIPT': (
            '35-115:stick 0 -1,300-355:stick -0.8 -0.6,356-395:stick -0.3 -0.95,396-560:press CIRCLE,'
            '567-648:stick 0 -1,649-686:press CIRCLE,687-704:press CIRCLE,687-704:stick 0 -1,'
            '748-755:press CROSS,820-994:press CIRCLE,1130:stick 0 0'
        ),
        'RC_QA_ROUTE': """
            walk 370.80 194.40 162;
            jump 364.75 190.50 162.2 2.8;
            walk 358.80 186.30 163.1;
            walk 356.661 184.894 162.766;
            pad 0-8:press TRIANGLE,110:stick 0 0;
            walk 314.70135 224 128.90625
        """,
    }, {3}),
    'endako-electrolyzer': (3, {
        'RC_SCENES': '0', 'RC_HERO_AT': '276.17484,238.8451,127.23059,-1.9',
        'RC_GIVE_ITEMS': '38,30',
        'RC_QA_TICKS': '1850', 'RC_QA_CAPTURE_FROM': '260', 'RC_QA_CAPTURE_EVERY': '12', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '0896', 'RC_MOBY_TRACE_EVERY': '10', 'RC_MOBY_PV': '11c',
        'RC_QA_ROUTE': """
            pad 24-28:press TRIANGLE,45:stick 0 0;
            electrolyze first-board-solved 1600 actor 0896 282 5;
            wait normal-controls-return 180 playable 3;
            pad 20:stick 0 0
        """,
    }, {3}),
    'endako-first-crane': (3, {
        'RC_SCENES': '0', 'RC_GIVE_ITEMS': '38',
        'RC_QA_TICKS': '9000', 'RC_QA_CAPTURE_EVERY': '56', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': ';\n'.join(read_route(HERE / 'qa_routes' / name) for name in (
            'endako-entry-panel.txt', 'endako-first-crane.txt', 'endako-first-crane-crate.txt',
        )),
    }, {3}),
    'endako-second-crane': (3, {
        'RC_GIVE_ITEMS': '38', 'RC_QA_TICKS': '16000', 'RC_QA_CAPTURE_EVERY': '98', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': ';\n'.join(read_route(HERE / 'qa_routes' / name) for name in (
            'endako-entry-panel.txt', 'endako-first-crane.txt', 'endako-first-crane-crate.txt',
            'endako-first-crane-exit.txt', 'endako-second-crane.txt',
        )),
    }, {3}),
    'endako-clank-first-bridge': (3, {
        'RC_SCENES': '1', 'RC_HERO_AT': '191.34,309.28,140,0.75', 'RC_GIVE_ITEMS': '38',
        'RC_QA_TICKS': '13000', 'RC_QA_CAPTURE_EVERY': '52', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '093c,0940,0964,097a,0e87,0ffd', 'RC_MOBY_TRACE_EVERY': '24',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'endako-clank-first-bridge.txt'),
    }, {3}),
    'endako-clank-rescue': (3, {
        'RC_SCENES': '1', 'RC_HERO_AT': '191.34,309.28,140,0.75', 'RC_GIVE_ITEMS': '38',
        'RC_QA_TICKS': '17000', 'RC_QA_CAPTURE_EVERY': '60', 'RC_QA_JOURNEY': '1',
        'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0940,0964,097a,0ffd,0a08,0ef9', 'RC_MOBY_TRACE_EVERY': '24',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'endako-clank-rescue.txt'),
    }, {3}),
    'endako-rescue-from-arrival': (3, {
        'RC_GIVE_ITEMS': '38', 'RC_QA_TICKS': '39000', 'RC_QA_CAPTURE_EVERY': '100', 'RC_QA_JOURNEY': '1',
        'RC_QA_OBJECTIVES': '1', 'RC_MOBY_TRACE': '0940,0964,097a,0ffd,0a08,0ef9', 'RC_MOBY_TRACE_EVERY': '25',
        'RC_QA_ROUTE': ';\n'.join(read_route(HERE / 'qa_routes' / name) for name in (
            'endako-entry-panel.txt', 'endako-first-crane.txt', 'endako-first-crane-crate.txt',
            'endako-first-crane-exit.txt', 'endako-crane-to-clank-rescue.txt',
        )),
    }, {3}),
    'endako-gunship-flyby': (3, {
        'RC_HERO_AT': '394.27,291.77,136.20313,.57',
        'RC_QA_TICKS': '800', 'RC_QA_CAPTURE_EVERY': '40', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': (
            'walk 396.35 293.13 136.2;walk 398.8 295.35 136;walk 401.2 297.75 136;'
            'walk 404 300.6 136;walk 406 301.65 136;walk 408.25 303.76 136;'
            'wait endako-gunship-flyby-seen 150 flag 10'
        ),
    }, {3}),
    'endako-gunship': (3, {
        'RC_HERO_AT': '435.25,373.52,155.05,-0.79', 'RC_GIVE_ITEMS': '2,26',
        # The flyby opens the mission on the approach to this rooftop.
        'RC_QA_STARTING_PROGRESS': 'flag=10',
        'RC_QA_TICKS': '11000', 'RC_QA_CAPTURE_EVERY': '42', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0c8a,0985,0c25', 'RC_MOBY_TRACE_EVERY': '30', 'RC_MOBY_PV': '20',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'endako-gunship.txt'),
    }, {3}),
    'endako-aimed-lancer': (3, {
        'RC_HERO_AT': '435.25,373.52,155.05,-0.79', 'RC_GIVE_ITEMS': '2,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '18000', 'RC_QA_CAPTURE_EVERY': '100', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0c8a', 'RC_MOBY_TRACE_EVERY': '30', 'RC_MOBY_PV': '20',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'endako-aimed-lancer.txt'),
    }, {3}),
    'endako-first-person-swingshot': (3, {
        'RC_HERO_AT': '401.1,223.1,154,-2.195', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_TICKS': '3300', 'RC_QA_CAPTURE_EVERY': '4', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'endako-first-person-swingshot.txt'),
    }, {3}),
    'siberius-gunship': (7, {
        'RC_HERO_AT': '312.35,727,210,-1.571', 'RC_GIVE_ITEMS': '2,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '30000', 'RC_QA_CAPTURE_EVERY': '100', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0e5f', 'RC_MOBY_TRACE_EVERY': '24', 'RC_MOBY_PV': '20,420',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'siberius-gunship.txt'),
    }, {7, 8}),
    'endako-vendor-close': (3, {
        'RC_HERO_AT': '297.70,244.99,125.50,.43', 'RC_GIVE_ITEMS': '2,30,42',
        'RC_QA_TICKS': '900', 'RC_QA_CAPTURE_EVERY': '30',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'endako-vendor-close.txt'),
    }, {3}),
    'endako-travel-pad-handoff': (3, {
        'RC_HERO_AT': '300.0,212.2,128.953,-1.57',
        'RC_QA_JOURNEY': '1', 'RC_QA_TICKS': '3200', 'RC_QA_CAPTURE_EVERY': '100',
        'RC_QA_ROUTE': (
            'wait endako-ship-approach 80 playable 3;'
            'pad 1:press TRIANGLE,170:stick 0 0;'
            'wait endako-travel-menu 1200 travel-menu;'
            'menu 12:press TRIANGLE;'
            'wait endako-return-to-pad 1500 playable 3'
        ),
    }, {3}),
    'wupash-to-maktar': (25, {
        'RC_QA_TICKS': '20000', 'RC_QA_CAPTURE_EVERY': '135', 'RC_QA_JOURNEY': '1',
        'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'wupash-to-maktar.txt'),
    }, {25, 2}),
    'barlow-village-gate': (4, {
        'RC_QA_TICKS': '12000', 'RC_QA_CAPTURE_EVERY': '70', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '08ba,0d61,0ff8', 'RC_MOBY_TRACE_EVERY': '80',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-village-gate.txt'),
    }, {4}),
    'barlow-western-path': (4, {
        'RC_QA_TICKS': '12000', 'RC_QA_CAPTURE_EVERY': '60', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '08ba,0d61,0ff8', 'RC_MOBY_TRACE_EVERY': '60',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-western-path.txt'),
    }, {4}),
    'barlow-fire-ring-door': (4, {
        'RC_SCENES': '0', 'RC_HERO_AT': '243.35,237.87,54.26,0.0', 'RC_GIVE_ITEMS': '2,5,30',
        'RC_QA_TICKS': '10000', 'RC_QA_CAPTURE_EVERY': '65', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-fire-ring-door.txt'),
    }, {4}),
    'barlow-native-tribesmen': (4, {
        'RC_HERO_AT': '299.4073,201.1225,55.0,-0.6', 'RC_GIVE_ITEMS': '2,5,30',
        'RC_SCENES': '1', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_TICKS': '23500', 'RC_QA_CAPTURE_EVERY': '90',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-native-tribesmen.txt'),
    }, {4}),
    'barlow-machinery-wheel': (4, {
        'RC_HERO_AT': '288.5932,438.9256,56.0,1.967', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_TICKS': '1700', 'RC_QA_CAPTURE_EVERY': '48', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-machinery-wheel.txt'),
    }, {4}),
    'barlow-swingshot-ferry-summon': (4, {
        'RC_HERO_AT': '237.1,438.25,58.9375,-2.73', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_TICKS': '1800', 'RC_QA_CAPTURE_EVERY': '32', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '00d0,00d1,09bd', 'RC_MOBY_TRACE_EVERY': '8',
        'RC_QA_ROUTE': 'pad 0-108:press CIRCLE,109:stick 0 0;'
                       'wait barlow-second-ferry-summoned 180 actor 09bd 355 6;'
                       'wait barlow-second-ferry-at-near-dock 480 actor 09bd 355 4;'
                       'jump 231.9 436.1 60.25 3.3 high;'
                       'wait barlow-second-ferry-aboard 120 on-actor 09bd 355;'
                       'wait barlow-second-ferry-at-far-dock 850 actor 09bd 355 3;'
                       'wait barlow-second-ferry-ridden 200 location 220.7 430.75 61.0 4.6;'
                       'jump 217.5 429.0 58.94 2.6 high;'
                       'wait barlow-second-ferry-far-bank 120 location 217.7 429.09 58.94 2.0',
    }, {4}),
    'barlow-gadgetron-return': (4, {
        'RC_HERO_AT': '361.2,234.95,56.05,-0.52',
        'RC_QA_STARTING_PROGRESS': 'scene=61,planet=2,visited=25,visited=2',
        'RC_QA_STARTING_BOLTS': '50000', 'RC_AUDIO': '1',
        'RC_QA_TICKS': '9000', 'RC_QA_CAPTURE_EVERY': '120', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-gadgetron-return.txt'),
    }, {4, 2}),
    'barlow-maktar-return': (4, {
        'RC_HERO_AT': '315.25,308.65,52.43,0',
        'RC_QA_STARTING_PROGRESS': 'planet=2,visited=25,visited=2',
        'RC_AUDIO': '1', 'RC_QA_TICKS': '5500', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-maktar-return.txt'),
    }, {4, 2}),
    'barlow-water-tunnel': (4, {
        'RC_HERO_AT': '217.6882,429.09045,59.0,-2.676', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_TICKS': '1500', 'RC_QA_CAPTURE_EVERY': '24', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-water-tunnel.txt'),
    }, {4}),
    'barlow-first-two-machinery-hooks': (4, {
        'RC_HERO_AT': '305.68124,331.34332,56.0,1.64', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_TICKS': '2700', 'RC_QA_CAPTURE_EVERY': '24', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-first-two-machinery-hooks.txt'),
    }, {4}),
    'barlow-machinery-swing-transfer': (4, {
        'RC_HERO_AT': '202.8467,466.2689,58.984375,1.284', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_TICKS': '1800', 'RC_QA_CAPTURE_EVERY': '24', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-machinery-swing-transfer.txt'),
    }, {4}),
    'barlow-wheel-after-short-stop': (4, {
        'RC_HERO_AT': '202.8467,466.2689,58.984375,1.284', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_TICKS': '2250', 'RC_QA_CAPTURE_EVERY': '24', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': 'pad 242:stick 0 0;' + read_route(HERE / 'qa_routes' / 'barlow-machinery-swing-transfer.txt'),
        'RC_MOBY_TRACE': '0968,0969', 'RC_MOBY_TRACE_EVERY': '30', 'RC_MOBY_PV': '1c',
    }, {4}),
    'barlow-upper-water-tunnel': (4, {
        'RC_HERO_AT': '235.0,524.4,62.0,1.12', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_JOURNEY': '1', 'RC_QA_CAPTURE_EVERY': '38', 'RC_QA_TICKS': '8000',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-upper-water-tunnel.txt'),
    }, {4}),
    'barlow-third-wheel-ferry': (4, {
        'RC_HERO_AT': '278.39108,531.6078,58.828125,-0.65', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_TICKS': '3300', 'RC_QA_CAPTURE_EVERY': '60', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-third-wheel-ferry.txt'),
    }, {4}),
    'barlow-ruined-machinery': (4, {
        'RC_HERO_AT': '338.5,367.5,63.0,1.5708', 'RC_QA_TICKS': '7200',
        'RC_QA_CAPTURE_EVERY': '32', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0e8b,0f9c,0d3e', 'RC_MOBY_TRACE_EVERY': '15', 'RC_MOBY_PV': '0,14',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-frozen-figure.txt'),
    }, {4}),
    'barlow-thermanator-purchase': (4, {
        'RC_HERO_AT': '338.5,367.5,63.0,1.5708', 'RC_QA_STARTING_BOLTS': '12000',
        'RC_QA_TICKS': '12500', 'RC_QA_CAPTURE_EVERY': '48', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-thermanator-purchase.txt'),
    }, {4}),
    'barlow-final-hook-thermanator': (4, {
        'RC_HERO_AT': '338.35855,420.37762,62.140625,-1.57', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_STARTING_BOLTS': '12000',
        'RC_QA_TICKS': '12500', 'RC_QA_CAPTURE_EVERY': '30', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-final-hook-thermanator.txt'),
    }, {4}),
    'barlow-return-pools': (4, {
        'RC_HERO_AT': '338.35855,420.37762,62.140625,-1.57', 'RC_GIVE_ITEMS': '2,13',
        'RC_QA_STARTING_BOLTS': '12000',
        'RC_QA_TICKS': '12500', 'RC_QA_CAPTURE_EVERY': '40', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-return-pools.txt'),
    }, {4}),
    'barlow-factory-through-feltzin': (4, {
        'RC_HERO_AT': '338.35855,420.37762,62.140625,-1.57', 'RC_GIVE_ITEMS': '2,13',
        # The separately tested hoverbike race unlocks Feltzin before takeoff.
        'RC_QA_STARTING_BOLTS': '12000', 'RC_QA_STARTING_PROGRESS': 'planet=5',
        'RC_QA_TICKS': '46000', 'RC_QA_CAPTURE_EVERY': '80', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': ';'.join((
            read_route(HERE / 'qa_routes' / 'barlow-return-pools.txt'),
            read_route(HERE / 'qa_routes' / 'barlow-factory-to-feltzin.txt'),
            FELTZIN_ASSAULT_ROUTE,
            read_route(HERE / 'qa_routes' / 'feltzin-travel-to-notak.txt'),
        )),
    }, {4, 5, 6}),
    'barlow-hoverbike-entry': (4, {
        'RC_SCENES': '0', 'RC_HERO_AT': '388.4,271.8,56,1.57', 'RC_GIVE_ITEMS': '38',
        'RC_QA_TICKS': '1880', 'RC_QA_CAPTURE_EVERY': '12',
        'RC_MOBY_TRACE': '0896,0bbc', 'RC_MOBY_TRACE_EVERY': '2', 'RC_MOBY_PV': '11c,30c,318,394',
        'RC_PLAY_SCRIPT': (
            '20:press TRIANGLE,478:press SQUARE,599:press SQUARE,800:press SQUARE,890:press SQUARE,'
            '975:press SQUARE,1120:press SQUARE,1160:press TRIANGLE,1600:press TRIANGLE,1630:press CROSS,1785-1880:press CROSS'
        ),
    }, {4}),
    'barlow-hoverbike-race': (4, {
        'RC_SCENES': '1', 'RC_HERO_AT': '388.4,271.8,56,1.57', 'RC_GIVE_ITEMS': '38',
        'RC_QA_TICKS': '33000', 'RC_QA_CAPTURE_EVERY': '60', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0c38,0896,0bbc', 'RC_MOBY_TRACE_EVERY': '20',
        'RC_MOBY_PV': '30c,310,314,318,31c,320,33c,338,394',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'barlow-hoverbike-race.txt'),
    }, {4}),
    'tabora-canyon': (8, {
        'RC_GIVE_ITEMS': '2,30',
        'RC_QA_TICKS': '7400', 'RC_QA_CAPTURE_FROM': '4200', 'RC_QA_CAPTURE_EVERY': '63',
        'RC_QA_ROUTE': (HERE / 'qa_routes' / 'tabora-canyon.txt').read_text(),
    }, {8}),
    'tabora-canyon-shelf': (8, {
        'RC_SCENES': '0', 'RC_GIVE_ITEMS': '2,30',
        'RC_QA_TICKS': '9600', 'RC_QA_CAPTURE_EVERY': '70', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'tabora-canyon-shelf.txt'),
    }, {8}),
    'tabora-wrench-upgrade': (8, {
        'RC_SCENES': '1', 'RC_GIVE_ITEMS': '2,30',
        'RC_QA_TICKS': '16800', 'RC_QA_CAPTURE_EVERY': '45', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'tabora-wrench-upgrade.txt'),
    }, {8}),
    'tabora-first-swingshot': (8, {
        'RC_SCENES': '0', 'RC_HERO_AT': '540.8,174.85,69.98,1.65',
        'RC_GIVE_ITEMS': '2,30,13', 'RC_ITEM_ROWS': '10:56',
        'RC_QA_TICKS': '1300', 'RC_QA_CAPTURE_EVERY': '10', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'tabora-first-swingshot.txt'),
    }, {8}),
    'tabora-native-tunnel-exit': (8, {
        'RC_HERO_AT': '540.8,174.85,69.98,1.65', 'RC_GIVE_ITEMS': '2,30,13', 'RC_ITEM_ROWS': '10:56',
        'RC_QA_TICKS': '4200', 'RC_QA_CAPTURE_EVERY': '14', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'tabora-native-tunnel-exit.txt'),
    }, {8}),
    'tabora-first-hook-to-mystic': (8, {
        'RC_HERO_AT': '540.8,174.85,69.98,1.65', 'RC_GIVE_ITEMS': '2,30,13', 'RC_ITEM_ROWS': '10:56',
        'RC_QA_TICKS': '7600', 'RC_QA_CAPTURE_EVERY': '22', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'tabora-first-hook-to-mystic.txt'),
    }, {8}),
    'tabora-desert-crystal': (8, {
        'RC_HERO_AT': '540.8,174.85,69.98,1.65', 'RC_GIVE_ITEMS': '2,30,13', 'RC_ITEM_ROWS': '10:56',
        'RC_QA_TICKS': '6600', 'RC_QA_CAPTURE_EVERY': '35', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '096a', 'RC_MOBY_TRACE_EVERY': '12',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'tabora-desert-crystal.txt'),
    }, {8}),
    'tabora-crystal-pickup': (8, {
        'RC_HERO_AT': '573.51,247.17,47.0,1.9', 'RC_GIVE_ITEMS': '2,30', 'RC_ITEM_ROWS': '10:56',
        'RC_QA_TICKS': '9000', 'RC_QA_CAPTURE_EVERY': '28', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '096a,08c4', 'RC_MOBY_TRACE_EVERY': '12', 'RC_MOBY_PV': '20,24',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'tabora-crystal-pickup.txt'),
    }, {8}),
    'tabora-crystal-trade-bridge': (8, {
        'RC_HERO_AT': '573.51,247.17,47.0,1.9', 'RC_GIVE_ITEMS': '2,30,37',
        'RC_ITEM_ROWS': '10:56,37:76', 'RC_QA_TICKS': '33000', 'RC_QA_CAPTURE_EVERY': '85',
        'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'tabora-crystal-trade-bridge.txt'),
    }, {8}),
    'tabora-lava-glide': (8, {
        # The wrench upgrade puts the mission director on the upper chunk.
        'RC_HERO_AT': '402.32202,227.3003,170.5766,2.60', 'RC_GIVE_ITEMS': '2', 'RC_ITEM_ROWS': '10:56',
        'RC_QA_TICKS': '900', 'RC_QA_CAPTURE_EVERY': '30', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': (
            'wait tabora-lava-overlook 120 location 402.32 227.30 170.58 0.8;'
            'pad 8:stick 0 0;'
            'jump 398.0 237.75 162.04 3.0 glide;'
            'wait tabora-glider-chamber-approach 120 location 398.0 237.75 162.04 4.0'
        ),
    }, {8}),
    'tabora-glider-pickup': (8, {
        'RC_HERO_AT': '382.76,265.85,161.5625,1.56', 'RC_GIVE_ITEMS': '2,30,13', 'RC_ITEM_ROWS': '10:56',
        # The tunnel exit unlocks Dobbo and opens Explore the Area.
        'RC_QA_STARTING_PROGRESS': 'planet=9',
        'RC_QA_TICKS': '8500', 'RC_QA_CAPTURE_EVERY': '12', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0e5b,0905,0988', 'RC_MOBY_TRACE_EVERY': '4',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'tabora-glider-pickup.txt'),
    }, {8}),
    'dobbo-repair-generator': (9, {
        'RC_HERO_AT': '316,590.3,394.05,-1.57', 'RC_GIVE_ITEMS': '2,21,38,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '11500', 'RC_QA_CAPTURE_EVERY': '40', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0896,0905,0e1a,0e10,0cbc', 'RC_MOBY_TRACE_EVERY': '20',
        'RC_MOBY_PV': '20,78,f0,104,114,118,350,36c',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'dobbo-repair-generator.txt'),
    }, {9}),
    'dobbo-thug-leader': (9, {
        'RC_HERO_AT': '480.15,487.9,422.5,1.57', 'RC_GIVE_ITEMS': '2,13,21,36,38,30,23',
        # The transmission introduction precedes the Mathematician meeting.
        'RC_QA_STARTING_PROGRESS': 'scene=95',
        'RC_QA_TICKS': '105000', 'RC_QA_CAPTURE_EVERY': '480', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'dobbo-thug-leader.txt'),
    }, {9, 22}),
    'dobbo-orbit-return-camera': (9, {
        'RC_SCENES': '0', 'RC_QA_STARTING_PROGRESS': 'flag=45,flag=46',
        'RC_QA_TICKS': '160', 'RC_QA_CAPTURE_FROM': '1', 'RC_QA_CAPTURE_EVERY': '4',
        'RC_PLAY_SCRIPT': '159:stick 0 0',
    }, {9}),
    'dobbo-airborne-gun-camera': (9, {
        'RC_HERO_AT': '480.15,487.9,422.5,1.57', 'RC_GIVE_ITEMS': '2,13,21,36,38,30,23',
        'RC_QA_STARTING_PROGRESS': 'scene=95', 'RC_QA_TICKS': '3400', 'RC_QA_CAPTURE_EVERY': '16',
        'RC_QA_JOURNEY': '1', 'RC_MOBY_TRACE': '0100', 'RC_MOBY_TRACE_EVERY': '6', 'RC_MOBY_PV': '18',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'dobbo-orbit-approach.txt')
            + ';pad 0-35:stick .03947 -.89474,0-35:press CIRCLE,39:stick 0 0',
    }, {9, 22}),
    'dobbo-transmission-purchase': (9, {
        'RC_HERO_AT': '316,590.3,394.05,-1.57', 'RC_GIVE_ITEMS': '2,21,38,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_STARTING_BOLTS': '12000', 'RC_QA_TICKS': '17000',
        'RC_QA_CAPTURE_EVERY': '65', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            read_route(HERE / 'qa_routes' / 'dobbo-repair-generator.txt') + ';'
            'walk 227.05 473.0 324.81;walk 227.05 469.0 324.81;walk 227.05 465.0 324.81;'
            'walk 227.07 463.05 325.00;pad 30:stick 0 0;pad 0-6:press TRIANGLE,110:stick 0 0;'
            'wait dobbo-returned-to-seller-platform 1000 location 316 592 394 2;'
            'wait dobbo-seller-power-restored-cutscene 800 scene 96;'
            'wait dobbo-seller-offers-transmission 5200 actor 0e10 305 7;'
            'walk 315.9 594.0 394;face 1.60;pad 0-6:press TRIANGLE,85:stick 0 0;'
            'wait dobbo-transmission-sale 6200 planet 10;wait dobbo-sale-control-returns 500 playable 9'
        ),
    }, {9}),
    'dobbo-pause-swingshot': (9, {
        'RC_HERO_AT': '316.0,498.36523,369.6979,1.565', 'RC_GIVE_ITEMS': '2,13,23',
        'RC_QA_TICKS': '1500', 'RC_QA_CAPTURE_EVERY': '27', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': (
            'pad 35:stick 0 0;pad 0:press START;'
            'menu 8-11:press DOWN,28-31:press CROSS,48-51:press CROSS,70-73:press START,96:press SQUARE;'
            'wait dobbo-swingshot-equipped 360 actor 00d0 -1 1'
        ),
    }, {9}),
    'dobbo-hover-pad-ride': (9, {
        'RC_HERO_AT': '312.68936,570.976,371.4,1.57', 'RC_GIVE_ITEMS': '2',
        'RC_QA_TICKS': '800', 'RC_QA_CAPTURE_EVERY': '18', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': (
            'wait dobbo-hover-pad-started 150 actor 0e84 321 2;'
            'wait dobbo-hover-pad-arrived 340 actor 0e84 321 3;'
            'wait dobbo-rider-at-top 95 location 312.689 571.7 394.95 1.8'
        ),
    }, {9}),
    'feltzin-cruiser-assault': (5, {
        'RC_QA_TICKS': '22000', 'RC_QA_CAPTURE_EVERY': '80', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': FELTZIN_ASSAULT_ROUTE,
    }, {5}),
    'feltzin-through-notak-wharf': (5, {
        'RC_GIVE_ITEMS': '2,13,23,30,36,39,42,46', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '65000', 'RC_QA_CAPTURE_EVERY': '80', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': FELTZIN_ASSAULT_ROUTE + ';' + read_route(HERE / 'qa_routes' / 'feltzin-through-notak-wharf.txt'),
    }, {5, 6}),
    'notak-transmission-purchase': (6, {
        'RC_HERO_AT': '454.12,264.0,68.9375,-1.57', 'RC_QA_STARTING_BOLTS': '6000',
        'RC_QA_TICKS': '14500', 'RC_QA_CAPTURE_EVERY': '54', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait notak-seller-intro 500 scene 74;wait notak-seller-ready 4200 actor 0ccf 486 4;'
            'walk 454.50 249.65 68.921875;face -2.35;pad 0-7:press TRIANGLE,100:stick 0 0;'
            'wait notak-transmission-sale 6200 planet 7;wait notak-sale-control-returns 600 playable 6'
        ),
    }, {6}),
    'notak-thermanator-freeze': (6, {
        'RC_HERO_AT': '298.31427,261.77054,51.0,2.35', 'RC_GIVE_ITEMS': '2,39',
        'RC_QA_TICKS': '900', 'RC_QA_CAPTURE_EVERY': '22', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': (
            'wait notak-thermanator-in-hand 100 actor 0fb0 -1 2;'
            'face 2.35;pad 0-180:press CIRCLE,200:stick 0 0;'
            'wait notak-wharf-water-freezes 90 actor 0fb2 650 2;'
            'wait notak-wharf-ice-settles 160 frozen 0fb2 650;'
            'walk 293.5 265.9 50.5;'
            'wait notak-standing-on-the-ice 120 location 293.5 265.9 50.5 .7'
        ),
    }, {6}),
    'notak-wharf': (6, {
        'RC_HERO_AT': '310.4,246.5,50.3,2.18',
        'RC_GIVE_ITEMS': '2,13,23,36,42,30,39', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '52000', 'RC_QA_CAPTURE_EVERY': '75', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0fb0,0fb2,0e8f,0e90,0849', 'RC_MOBY_TRACE_EVERY': '35',
        'RC_MOBY_PV': '14,40,54,5c,bc',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'notak-wharf.txt'),
    }, {6}),
    'notak-promenade-boost': (6, {
        'RC_HERO_AT': '208.4,263.1,69.3,3.1', 'RC_GIVE_ITEMS': '2',
        'RC_QA_TICKS': '3800', 'RC_QA_CAPTURE_EVERY': '24', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait notak-promenade-finish-area 1000 playable 6;'
            'walk 203.297 262.868 69.1;'
            'wait notak-promenade-native-flag 180 flag 24;'
            'pad 80:stick 0 0'
        ),
    }, {6}),
    'hrugis-flight-after-intro': (10, {
        'RC_QA_TICKS': '2400', 'RC_QA_CAPTURE_EVERY': '45', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': (
            'wait hrugis-intro 300 scene 104;'
            'wait hrugis-flight-start 2000 playable 10;'
            'pad 6:stick 0 0;'
            'pad 0-180:stick .5 -.5,30-120:press SQUARE,250:stick 0 0;'
            'wait hrugis-flight-remains-active 30 playable 10'
        ),
    }, {10}),
    'hrugis-defense-carriers': (10, {
        'RC_QA_TICKS': '36000', 'RC_QA_CAPTURE_EVERY': '145',
        'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait hrugis-intro 2400 scene 104;'
            'wait hrugis-controllable 4500 playable 10;'
            'pad 0-4:press CROSS,30-34:press CROSS,75:stick 0 0;'
            'engage hrugis-defenses-disabled 28500 planet 12'
        ),
    }, {10}),
    'gorn-capital-ship-assault': (15, {
        'RC_QA_TICKS': '85000', 'RC_QA_CAPTURE_EVERY': '190',
        'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait gorn-controllable 6000 playable 15;'
            'pad 0-4:press CROSS,30-34:press CROSS,75:stick 0 0;'
            'engage gorn-fleet-defeated 79000 planet 16'
        ),
    }, {15}),
    'yeedil-receiver-chain': (20, {
        'RC_HERO_AT': '435.2927,186.6282,101.078125,2.11', 'RC_GIVE_ITEMS': '2,55',
        'RC_QA_TICKS': '5200', 'RC_QA_CAPTURE_EVERY': '10', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'yeedil-first-receivers.txt'),
    }, {20}),
    'yeedil-red-receiver': (20, {
        'RC_HERO_AT': '435.2927,186.6282,101.078125,2.11', 'RC_GIVE_ITEMS': '2,55',
        'RC_QA_TICKS': '4200', 'RC_QA_CAPTURE_EVERY': '40', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'yeedil-red-receiver.txt'),
    }, {20}),
    'yeedil-swingshot-switch': (20, {
        'RC_HERO_AT': '435.2927,186.6282,101.078125,2.11', 'RC_GIVE_ITEMS': '3,13,27,37,55',
        'RC_QA_TICKS': '5500', 'RC_QA_CAPTURE_EVERY': '36', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'yeedil-swingshot-switch.txt'),
    }, {20}),
    'yeedil-swingshot-crossing': (20, {
        'RC_HERO_AT': '435.2927,186.6282,101.078125,2.11', 'RC_GIVE_ITEMS': '3,13,27,37,55',
        'RC_QA_TICKS': '5500', 'RC_QA_CAPTURE_EVERY': '36', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'yeedil-swingshot-crossing.txt'),
    }, {20}),
    'yeedil-receiver-combat': (20, {
        'RC_HERO_AT': '401.1365,344.38995,106.095726,1.60', 'RC_GIVE_ITEMS': '3,13,27,37,55',
        'RC_QA_TICKS': '3600', 'RC_QA_CAPTURE_EVERY': '35', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'yeedil-receiver-combat.txt'),
    }, {20}),
    'yeedil-laboratory-teleporter': (20, {
        'RC_SCENES': '0', 'RC_HERO_AT': '425.89,345.42,104.03125,1.57',
        'RC_QA_TICKS': '1000', 'RC_QA_CAPTURE_EVERY': '4', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': (
            'wait yeedil-telepad-approach 160 playable 20;'
            'walk 425.74 347.07 104.05;wait yeedil-telepad-supported 90 on-actor 0c60 302;'
            'pad 4-9:press TRIANGLE,10:stick 0 0;'
            'wait yeedil-telepad-arrival 500 location 746.83 506.0 376.7 3.5;'
            'wait yeedil-telepad-fade-out-finished 180 actor 0c60 303 4;'
            'walk 746.83 509.15 376.64;'
            'wait yeedil-laboratory-corridor-reached 90 location 746.83 509.15 376.64 .7'
        ),
    }, {20}),
    'yeedil-laboratory-cinematic': (20, {
        'RC_HERO_AT': '702,595,386.15,3.14',
        'RC_QA_TICKS': '19000', 'RC_QA_CAPTURE_EVERY': '80', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'yeedil-laboratory-cinematic.txt'),
    }, {20}),
    'yeedil-protopet-floors': (20, {
        'RC_HERO_AT': '175.715,607.179,385.8292,1.57', 'RC_GIVE_ITEMS': '3,30,42,37',
        'RC_ITEM_ROWS': '37:76', 'RC_MOBY_TRACE': '11e0', 'RC_MOBY_PV': '1858', 'RC_MOBY_TRACE_EVERY': '60',
        'RC_QA_TICKS': '13500', 'RC_QA_CAPTURE_EVERY': '135', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'yeedil-protopet-floors.txt'),
    }, {20}),
    'yeedil-final-boss-and-movies': (20, {
        'RC_HERO_AT': '175.715,607.179,385.8292,1.57', 'RC_GIVE_ITEMS': '3,44',
        'RC_QA_TICKS': '61000', 'RC_QA_CAPTURE_EVERY': '180', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'yeedil-final-boss-and-movies.txt'),
    }, {20}),
    'joba-arena-entry': (11, {
        'RC_HERO_AT': '359.751,595.847,157.73347,0.6632251',
        'RC_PLAY_SCRIPT': '48-52:press TRIANGLE',
        'RC_QA_TICKS': '760', 'RC_QA_CAPTURE_EVERY': '36',
        'RC_MOBY_TRACE': '0d8a,0df9', 'RC_MOBY_TRACE_EVERY': '3',
    }, {11}),
    'joba-gravity-boots': (11, {
        'RC_HERO_AT': '359.751,595.847,157.73347,0.6632251', 'RC_GIVE_ITEMS': '3,30,37', 'RC_ITEM_ROWS': '37:76',
        'RC_QA_TICKS': '34800', 'RC_QA_CAPTURE_EVERY': '100', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0d8a,0df9,0d4a', 'RC_MOBY_TRACE_EVERY': '35', 'RC_MOBY_PV': '140,188',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'joba-gravity-boots.txt'),
    }, {11}),
    'joba-upper-arena': (11, {
        'RC_HERO_AT': '359.751,595.847,157.73347,0.6632251', 'RC_GIVE_ITEMS': '3,30,37', 'RC_ITEM_ROWS': '37:76',
        'RC_QA_TICKS': '35500', 'RC_QA_CAPTURE_EVERY': '52', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0d8a', 'RC_MOBY_TRACE_EVERY': '35',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'joba-upper-arena.txt'),
    }, {11}),
    'joba-infiltrator': (11, {
        'RC_HERO_AT': '359.751,595.847,157.73347,0.6632251', 'RC_GIVE_ITEMS': '3,30,37', 'RC_ITEM_ROWS': '37:76',
        'RC_QA_TICKS': '52000', 'RC_QA_CAPTURE_EVERY': '110', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0d8a', 'RC_MOBY_TRACE_EVERY': '35', 'RC_MOBY_PV': '140,188',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'joba-infiltrator.txt'),
    }, {11}),
    'joba-levitator-purchase': (11, {
        'RC_HERO_AT': '253.68326,547.6151,118.83049,1.94', 'RC_QA_STARTING_BOLTS': '20000',
        'RC_QA_TICKS': '15000', 'RC_QA_CAPTURE_EVERY': '65', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait joba-levitator-introduction 700 scene 107;'
            'wait joba-levitator-offered 6500 actor 0e95 571 4;'
            'walk 252.62 549.70 118.83;pad 30:stick 0 0;'
            'pad 0-4:press TRIANGLE,75:stick 0 0;'
            'wait joba-levitator-sale 600 scene 108;'
            'wait joba-levitator-awarded 7000 item 8;'
            'wait joba-levitator-field 900 playable 11'
        ),
    }, {11}),
    'joba-hoverbike-entry': (11, {
        'RC_SCENES': '0', 'RC_HERO_AT': '495,311.7,100.52,-1.4',
        'RC_QA_TICKS': '300', 'RC_QA_CAPTURE_EVERY': '12',
        'RC_MOBY_TRACE': '0bbc', 'RC_MOBY_TRACE_EVERY': '2', 'RC_MOBY_PV': '30c,318,394',
        'RC_PLAY_SCRIPT': '20:press TRIANGLE,60:press CROSS,214-280:press CROSS,295:stick 0 0',
    }, {11}),
    'joba-hoverbike-first-lap': (11, {
        'RC_HERO_AT': '495,311.7,100.52,-1.4',
        'RC_QA_TICKS': '8600', 'RC_QA_CAPTURE_EVERY': '25', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'joba-hoverbike-first-lap.txt'),
    }, {11}),
    'joba-hoverbike-east-shortcut': (11, {
        'RC_HERO_AT': '495,311.7,100.52,-1.4',
        'RC_QA_TICKS': '8200', 'RC_QA_CAPTURE_EVERY': '25', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'joba-hoverbike-east-shortcut.txt'),
    }, {11}),
    'joba-hoverbike-boosted-lap': (11, {
        'RC_HERO_AT': '495,311.7,100.52,-1.4',
        'RC_QA_TICKS': '8200', 'RC_QA_CAPTURE_EVERY': '48', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '0bbc,0a99', 'RC_MOBY_TRACE_EVERY': '8', 'RC_MOBY_PV': '0,278,338',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'joba-hoverbike-boosted-lap.txt'),
    }, {11}),
    'joba-hoverbike-course': (11, {
        'RC_HERO_AT': '495,311.7,100.52,-1.4',
        'RC_QA_TICKS': '16500', 'RC_QA_CAPTURE_EVERY': '40', 'RC_QA_JOURNEY': '1',
        'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'joba-hoverbike-course.txt'),
    }, {11}),
    'todano-ship-ramp': (12, {
        'RC_SCENES': '0', 'RC_HERO_AT': '338.68,118.21,136.05,-0.52',
        'RC_QA_TICKS': '140', 'RC_QA_CAPTURE_EVERY': '12',
        'RC_PLAY_SCRIPT': '0-7:stick 0 -1,8-34:stick 0 0',
        'RC_QA_ROUTE': 'walk 339.98 118.05 136.46',
    }, {12}),
    'todano-qwark-figure-exchange': (12, {
        'RC_HERO_AT': '146.0,306.0,171.875,-1.69', 'RC_GIVE_ITEMS': '49,105',
        'RC_QA_TICKS': '32000', 'RC_QA_CAPTURE_EVERY': '65', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait todano-armory-employee-meeting 1500 scene 117;'
            'wait todano-armory-employee-ready 10500 actor 07d1 360 4;'
            'pad 15:stick 0 0,16-21:press TRIANGLE,35:stick 0 0;'
            'wait todano-figure-exchange-scene 1200 scene 118;'
            'wait todano-figure-reward-awarded 12000 item 7;'
            'wait todano-figure-exchange-finished 1200 playable 12'
        ),
    }, {12}),
    'todano-rocket-silo-hacker': (12, {
        'RC_HERO_AT': '227.74,225.90,158.95,3.14', 'RC_GIVE_ITEMS': '2,51',
        'RC_QA_TICKS': '3800', 'RC_QA_CAPTURE_EVERY': '60', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait todano-hacker-approach 2000 playable 12;'
            'pad 35:stick 0 0;walk 226.67 225.90 158.96;'
            'pad 0-5:press TRIANGLE,10:stick 0 0;'
            'hack todano-silo-panel-solved 1300 actor 0b29 427 8;'
            'wait todano-silo-field-open 600 flag 34;'
            'wait todano-silo-hacker-controls-return 600 playable 12'
        ),
    }, {12}),
    'todano-rocket-silo': (12, {
        # Carry the Sheepinator earned in the interior. Keep the Hacker equipped.
        'RC_HERO_AT': '227.74,225.90,158.95,3.14', 'RC_GIVE_ITEMS': '16,3,51',
        'RC_QA_TICKS': '41000', 'RC_QA_CAPTURE_EVERY': '90', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'todano-rocket-silo.txt'),
    }, {12}),
    'todano-interior-sheepinator': (12, {
        'RC_HERO_AT': '313.6,280.0,153.59375,0',
        'RC_QA_STARTING_PROGRESS': 'flag=35',
        'RC_QA_TICKS': '11000', 'RC_QA_CAPTURE_EVERY': '55', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait todano-interior-playable 2500 playable 12;'
            'walk 316.04 280.0 153.59375;'
            'wait todano-sheepinator-awarded 800 item 16;'
            'wait todano-sheepinator-scene 7000 scene 116;'
            'wait todano-interior-control-returns 1200 playable 12'
        ),
    }, {12}),
    'todano-interior-first-fence': (12, {
        'RC_HERO_AT': '249.0,295.02,161.5,-1.57', 'RC_GIVE_ITEMS': '3,13,32,37,51,27,46',
        'RC_QA_TICKS': '2600', 'RC_QA_CAPTURE_EVERY': '48', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'todano-interior-first-fence.txt'),
    }, {12}),
    'todano-interior-laser-room': (12, {
        'RC_HERO_AT': '204.51802,303.79153,157.0,3.12', 'RC_GIVE_ITEMS': '3,13,32,37,51,27,46',
        'RC_QA_TICKS': '6500', 'RC_QA_CAPTURE_EVERY': '65', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'todano-interior-laser-room.txt'),
    }, {12}),
    'todano-interior-battery': (12, {
        'RC_HERO_AT': '247.885,335.095,139.80,2.37', 'RC_GIVE_ITEMS': '3,13,32,37,51,27,46',
        'RC_QA_TICKS': '4000', 'RC_QA_CAPTURE_EVERY': '70', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'todano-interior-battery.txt'),
    }, {12}),
    'boldan-magnetic-wall': (13, {
        'RC_SCENES': '0', 'RC_HERO_AT': '322.5,304.9,178.2,0',
        'RC_GIVE_ITEMS': '19,10', 'RC_QA_TICKS': '276',
        'RC_QA_ROUTE': 'pad 0-240:stick 0 -1,270:stick 0 0',
        'RC_QA_WAYPOINTS': '325.25,304.07,165', 'RC_QA_CAPTURE_EVERY': '12',
        'RC_MOBY_TRACE': '0d65', 'RC_MOBY_TRACE_EVERY': '3',
    }, {13}),
    'boldan-entrance-switch': (13, {
        'RC_HERO_AT': '284.4,423.1,113.65,3.14', 'RC_GIVE_ITEMS': '3,19,20',
        'RC_QA_TICKS': '2300', 'RC_QA_CAPTURE_EVERY': '38', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'boldan-entrance-switch.txt'),
    }, {13}),
    'boldan-silver-city': (13, {
        'RC_HERO_AT': '284.4,423.1,113.65,3.14', 'RC_GIVE_ITEMS': '3,19,20',
        'RC_QA_TICKS': '4300', 'RC_QA_CAPTURE_EVERY': '42', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'boldan-silver-city.txt'),
    }, {13}),
    'boldan-blocked-line-release': (13, {
        'RC_HERO_AT': '284.4,423.1,113.65,3.14', 'RC_GIVE_ITEMS': '3,19,20',
        'RC_QA_TICKS': '2600', 'RC_QA_CAPTURE_EVERY': '8', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'boldan-blocked-line-release.txt'),
    }, {13}),
    'boldan-power-lines': (13, {
        'RC_HERO_AT': '284.4,423.1,113.65,3.14', 'RC_GIVE_ITEMS': '3,19,20',
        'RC_QA_TICKS': '8500', 'RC_QA_CAPTURE_EVERY': '40', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'boldan-power-lines.txt'),
    }, {13}),
    'boldan-wall-camera': (13, {
        'RC_SCENES': '0', 'RC_HERO_AT': '322.5,304.9,178.2,0',
        'RC_GIVE_ITEMS': '19,10', 'RC_QA_TICKS': '210',
        'RC_PLAY_SCRIPT': '0-48:stick 0 -1,208:stick 0 0',
        'RC_QA_CAPTURE_EVERY': '4', 'RC_MOBY_TRACE': '0d65', 'RC_MOBY_TRACE_EVERY': '3',
    }, {13}),
    'aranos-prison-camera': (14, {
        'RC_SCENES': '0',
        'RC_QA_TICKS': '250', 'RC_QA_CAPTURE_FROM': '180', 'RC_QA_CAPTURE_EVERY': '4',
        'RC_PLAY_SCRIPT': '0-120:stick 0 -1,250:stick 0 0',
    }, {14}),
    'aranos-prison-power': (14, {
        'RC_QA_TICKS': '36000', 'RC_QA_CAPTURE_EVERY': '100', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0964,0f4d,0ef9,0ae8,0d60,1100,10ff', 'RC_MOBY_TRACE_EVERY': '24',
        'RC_MOBY_PV': '0,18,64,68,3a4',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'aranos-prison-power.txt'),
    }, {14}),
    'aranos-hangar-reunion': (14, {
        'RC_HERO_AT': '355.15,288.5,142.35,1.57', 'RC_GIVE_ITEMS': '3,19',
        'RC_QA_STARTING_PROGRESS': ARANOS_PRISON_PROGRESS,
        'RC_QA_TICKS': '9500', 'RC_QA_CAPTURE_EVERY': '50', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait aranos-hangar-passage-playable 1000 playable 14;'
            'walk 355.15 292.45 142.35;wait aranos-reunion-scene 1200 scene 123;'
            'wait aranos-reunion-control 6500 playable 14'
        ),
    }, {14}),
    'aranos-upper-forcefield-pad': (14, {
        'RC_HERO_AT': '358.35,345.40,153.18,-0.67', 'RC_GIVE_ITEMS': '3,19',
        'RC_QA_STARTING_PROGRESS': ARANOS_PRISON_PROGRESS + ',scene=123',
        'RC_QA_TICKS': '9500', 'RC_QA_CAPTURE_EVERY': '50', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait aranos-forcefield-platform-playable 1400 playable 14;'
            'walk 361.92 342.42 152.82;walk 364.0 341.0 152.59;'
            'wait aranos-upper-forcefield-pad-pressed 500 actor 113b 678 2;'
            'wait aranos-forcefield-disabled 600 flag 43;pad 60:stick 0 0'
        ),
    }, {14}),
    'aranos-qwark-purchase': (14, {
        'RC_HERO_AT': '239.7,216.5,150,-1.98', 'RC_GIVE_ITEMS': '3,19',
        'RC_QA_STARTING_PROGRESS': ARANOS_PRISON_PROGRESS + ',scene=123,flag=43',
        'RC_QA_STARTING_BOLTS': '21500',
        'RC_QA_TICKS': '13500', 'RC_QA_CAPTURE_EVERY': '50', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait aranos-figure-seller-approach 900 playable 14;'
            'walk 239.30 214.65 150;walk 238.67 213.40 150;'
            'wait aranos-figure-offer-scene 1400 scene 126;'
            'wait aranos-figure-offer-active 4600 actor 10f3 558 4;'
            'wait aranos-figure-offer-controls 1500 playable 14;'
            'walk 238.67 213.40 150;face -1.99;'
            'pad 0-7:press TRIANGLE,8:stick 0 0;'
            'wait aranos-figure-purchase-scene 900 scene 127;'
            'wait aranos-figure-received 4400 item 49;'
            'wait aranos-figure-controls-return 1800 playable 14'
        ),
    }, {14}),
    'aranos-clank-lava-crossing': (14, {
        'RC_QA_TICKS': '4000', 'RC_QA_CAPTURE_EVERY': '12', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'aranos-clank-lava-crossing.txt'),
    }, {14}),
    'aranos-clank-hammer-bot': (14, {
        'RC_QA_TICKS': '9500', 'RC_QA_CAPTURE_EVERY': '12',
        'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': ';'.join(read_route(HERE / 'qa_routes' / name) for name in (
            'aranos-clank-lava-crossing.txt', 'aranos-clank-hammer-bot.txt',
        )),
    }, {14}),
    'snivelak-turret-engagement': (16, {
        'RC_HERO_AT': '632.35,523.75,100.08,3.14', 'RC_GIVE_ITEMS': '3,13,19,37', 'RC_ITEM_ROWS': '37:76',
        'RC_QA_TICKS': '13000', 'RC_QA_CAPTURE_EVERY': '44', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0f79,10ee,0f4e', 'RC_MOBY_TRACE_EVERY': '14', 'RC_MOBY_PV': '20,24,64,90,198,200,204,208,244,248,264',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'snivelak-turret-engagement.txt'),
    }, {16}),
    'snivelak-rescue-angela': (16, {
        'RC_HERO_AT': '632.35,523.75,100.08,3.14', 'RC_GIVE_ITEMS': '3,13,19,37', 'RC_ITEM_ROWS': '37:76',
        'RC_QA_TICKS': '125000', 'RC_QA_CAPTURE_EVERY': '180', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0f79,10ee,0f4e,0f78', 'RC_MOBY_TRACE_EVERY': '40',
        'RC_MOBY_PV': '20,24,64,90,198,200,204,208,244,248,264',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'snivelak-rescue-angela.txt'),
    }, {16}),
    'smolg-damosel-coordinates': (17, {
        'RC_HERO_AT': '611.83,409.70,149,-2.15', 'RC_QA_STARTING_BOLTS': '40000',
        'RC_QA_TICKS': '32000', 'RC_QA_CAPTURE_EVERY': '100', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait smolg-seller-introduction 700 scene 137;'
            'wait smolg-coordinates-for-sale 9000 actor 11a6 744 4;'
            'walk 610.25 406.70 149;pad 35:stick 0 0;pad 0-7:press TRIANGLE,70:stick 0 0;'
            'wait smolg-coordinates-sale-started 400 scene 138;'
            'wait smolg-damosel-unlocked 22000 planet 18;'
            'wait smolg-resume-after-purchase 1200 playable 17'
        ),
    }, {17}),
    'smolg-distribution-part': (17, {
        'RC_HERO_AT': '402.6,367.1,143.213,-1.80',
        'RC_QA_TICKS': '5800', 'RC_QA_CAPTURE_EVERY': '45', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'walk 401.35 363.3 143.213;'
            'walk 400.19 358.98 143.213;'
            'wait smolg-hypnomatic-part 200 flag 132;'
            'wait smolg-part-scene 400 scene 140;'
            'wait smolg-back-at-controls 4500 playable 17;'
            'walk 399.1 354.0 143.213;'
            'wait smolg-left-pickup-site 120 location 399.1 354.0 143.213 0.7'
        ),
    }, {17}),
    'smolg-warehouse-lift': (17, {
        'RC_HERO_AT': '157.35,592.25,154.21,0.62', 'RC_GIVE_ITEMS': '38',
        'RC_QA_TICKS': '24000', 'RC_QA_CAPTURE_EVERY': '75', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'smolg-warehouse-lift.txt'),
    }, {17}),
    'damosel-save-overrun-planet': (18, {
        'RC_HERO_AT': '603.1,482.1,133.51,1.57',
        'RC_QA_TICKS': '11000', 'RC_QA_CAPTURE_EVERY': '75', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'damosel-hypnotist-approach.txt'),
    }, {18}),
    # Smolg's pickup, the freight reward, and the Mystic's second trade.
    'damosel-hypnomatic-purchase': (18, {
        'RC_HERO_AT': '603.1,482.1,133.51,1.57', 'RC_QA_STARTING_BOLTS': '40000',
        'RC_QA_STARTING_PROGRESS': 'flag=132,flag=134,flag=137',
        'RC_QA_TICKS': '22000', 'RC_QA_CAPTURE_EVERY': '70', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'damosel-hypnomatic-purchase.txt'),
    }, {18}),
    'damosel-ultra-mech-pad': (18, {
        'RC_HERO_AT': '508.2,192.55,109.22,-1.52', 'RC_GIVE_ITEMS': '2',
        'RC_QA_TICKS': '16000', 'RC_QA_CAPTURE_EVERY': '55', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': DAMOSEL_MOON_LAUNCH + ';pad 40:stick 0 0',
    }, {18, 23}),
    'damosel-mothership-through-mapper': (18, {
        'RC_HERO_AT': '508.2,192.55,109.22,-1.52', 'RC_GIVE_ITEMS': '2',
        'RC_QA_TICKS': '225000', 'RC_QA_CAPTURE_EVERY': '360', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '0f7f,0f7e,120f,0e3b,0e3d', 'RC_MOBY_TRACE_EVERY': '360',
        'RC_MOBY_PV': '20,24,5b8,5bc,604,60c,610',
        'RC_QA_ROUTE': DAMOSEL_MOON_LAUNCH + ';' + read_route(
            HERE / 'qa_routes' / 'damosel-mothership-through-mapper.txt'),
    }, {18, 23}),
    'damosel-freight-rail-grind': (18, {
        'RC_HERO_AT': '504.268,393.7,99.55,1.5708', 'RC_GIVE_ITEMS': '2,20',
        'RC_QA_TICKS': '3600', 'RC_QA_CAPTURE_EVERY': '10', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': 'wait damosel-grind-approach 1000 playable 18;pad 195:stick 0 0',
    }, {18}),
    'damosel-freight-rail-transfers': (18, {
        'RC_HERO_AT': '508.27,243.2,111.22,1.5708', 'RC_GIVE_ITEMS': '2,20',
        'RC_QA_TICKS': '1200', 'RC_QA_CAPTURE_EVERY': '20', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'damosel-freight-rail-transfers.txt'),
    }, {18}),
    'damosel-freight-roof-jump': (18, {
        'RC_HERO_AT': '508.27,243.2,111.22,1.5708', 'RC_GIVE_ITEMS': '2,20',
        'RC_QA_TICKS': '4250', 'RC_QA_CAPTURE_EVERY': '20', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'damosel-freight-roof-jump.txt'),
    }, {18}),
    'damosel-freight-curved-rail': (18, {
        'RC_HERO_AT': '508.27,243.2,111.22,1.5708', 'RC_GIVE_ITEMS': '2,20',
        'RC_QA_TICKS': '6700', 'RC_QA_CAPTURE_EVERY': '20', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'damosel-freight-curved-rail.txt'),
    }, {18}),
    'damosel-freight-airborne-transfer': (18, {
        'RC_HERO_AT': '508.27,243.2,111.22,1.5708', 'RC_GIVE_ITEMS': '2,20',
        'RC_QA_TICKS': '6900', 'RC_QA_CAPTURE_EVERY': '20', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'damosel-freight-airborne-transfer.txt'),
    }, {18}),
    'damosel-freight-through-part': (18, {
        'RC_HERO_AT': '508.27,243.2,111.22,1.5708', 'RC_GIVE_ITEMS': '2,20',
        'RC_QA_TICKS': '12000', 'RC_QA_CAPTURE_EVERY': '40', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'damosel-freight-through-part.txt'),
    }, {18}),
    'damosel-freight-line-release': (18, {
        'RC_HERO_AT': '487.5969,413.56042,102.64,1.5708', 'RC_GIVE_ITEMS': '2,20',
        'RC_QA_TICKS': '600', 'RC_QA_CAPTURE_EVERY': '8', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': 'wait damosel-freight-line-approach 400 playable 18;pad 200:stick 0 0',
    }, {18}),
    'damosel-freight-orb-checkpoint': (18, {
        'RC_HERO_AT': '485.204,428.201,104.0,1.571', 'RC_GIVE_ITEMS': '2,20',
        'RC_QA_TICKS': '1800', 'RC_QA_CAPTURE_EVERY': '12', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait damosel-orb-landing-playable 480 playable 18;'
            'walk 485.17 432.15 104.0;'
            'wait damosel-freight-part-collected 200 flag 134;'
            'pad 60:stick 0 0'
        ),
    }, {18}),
    'grelbin-ice-field-mystic': (19, {
        'RC_QA_TICKS': '12000', 'RC_QA_CAPTURE_EVERY': '90', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'grelbin-ice-field-mystic.txt'),
    }, {19}),
    'grelbin-native-moonstone': (19, {
        'RC_SCENES': '0', 'RC_HERO_AT': '233.1,375.187,300.85,0.0',
        'RC_QA_JOURNEY': '1', 'RC_QA_TICKS': '1600', 'RC_QA_CAPTURE_EVERY': '25',
        'RC_MOBY_TRACE': '11c7,1266,09f3', 'RC_MOBY_TRACE_EVERY': '16', 'RC_MOBY_PV': '0,4,20,24',
        'RC_QA_ROUTE': (
            'wait grelbin-ice-playable 500 playable 19;'
            'walk 234.65 375.187 300.8;'
            'pad 0-4:press SQUARE,36-40:press SQUARE,72-76:press SQUARE,108-112:press SQUARE,'
            '144-148:press SQUARE,180-184:press SQUARE,216-220:press SQUARE,252-256:press SQUARE,265:stick 0 0;'
            'wait grelbin-ice-shattered 150 actor 11c7 1136 2;'
            'wait grelbin-moonstone-collected 320 actor 11c7 1136 253;'
            'wait grelbin-moonstone-credited 25 moonstones 1'
        ),
    }, {19}),
    'grelbin-first-moonstone-trade': (19, {
        'RC_GIVE_ITEMS': '2,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '32000', 'RC_QA_CAPTURE_EVERY': '100', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'grelbin-first-moonstone-trade.txt'),
    }, {19}),
    'grelbin-upper-moonstone-trade': (19, {
        'RC_HERO_AT': '215.8677,280.7181,306.0625,1.6274',
        'RC_GIVE_ITEMS': '2,51,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '82000', 'RC_QA_CAPTURE_EVERY': '180', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_MOBY_TRACE': '1271,1313,10d0,11c7', 'RC_MOBY_TRACE_EVERY': '120',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'grelbin-upper-moonstone-trade.txt'),
    }, {19}),
    'grelbin-find-angela': (19, {
        'RC_HERO_AT': '386.8,289.15,307.42,3.03',
        'RC_QA_TICKS': '26000', 'RC_QA_CAPTURE_EVERY': '130', 'RC_QA_JOURNEY': '1', 'RC_QA_OBJECTIVES': '1',
        'RC_QA_ROUTE': (
            'wait grelbin-house-approach 500 playable 19;'
            'walk 382.8 289.6 307.2;pad 0-38:stick 0 -.9,39:stick 0 0;'
            'wait grelbin-angela-meeting 600 scene 150;'
            'wait grelbin-angela-film 7500 scene 20;'
            'wait grelbin-angela-yeedil-info 10000 scene 151;'
            'wait grelbin-angela-coordinates 6000 planet 20;'
            'wait grelbin-angela-control-returned 1200 playable 19'
        ),
    }, {19}),
    'grelbin-cave-stairs': (19, {'RC_SCENES': '0', 'RC_HERO_AT': '272.31973,187.98674,11.888279,2.3294961',
                                 'RC_QA_TICKS': '240', 'RC_QA_CAPTURE_EVERY': '12',
                                 'RC_QA_WAYPOINTS': '263.5,197.6,13',
                                 'RC_PLAY_SCRIPT': '0-195:stick 0 -1,38-43:press CROSS,55-60:press CROSS'}, {19}),
    'grelbin-glider-to-cave-checkpoint': (19, {
        'RC_SCENES': '0', 'RC_HERO_AT': '146.13,353.92,107.0,-2.443',
        'RC_GIVE_ITEMS': '2,21,51', 'RC_QA_TICKS': '5000', 'RC_QA_CAPTURE_EVERY': '24', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'grelbin-glider-to-cave-checkpoint.txt'),
    }, {19}),
    'grelbin-lower-teleporter': (19, {
        'RC_SCENES': '0', 'RC_HERO_AT': '203.98,266.55,306.5,-2.3561945',
        'RC_QA_TICKS': '330', 'RC_QA_CAPTURE_EVERY': '12',
        'RC_PLAY_SCRIPT': '65:press TRIANGLE,85:press TRIANGLE,140-184:stick 0 -1,165-173:press CROSS,183-191:press CROSS',
    }, {19}),
    'museum-exhibit-camera': (21, {
        'RC_SCENES': '0', 'RC_HERO_AT': '260.36224,241.78682,72.375,-0.06860',
        'RC_QA_TICKS': '190', 'RC_QA_CAPTURE_EVERY': '12',
        'RC_PLAY_SCRIPT': '189:stick 0 0',
    }, {21}),
    'grelbin-cave-exit-marker': (19, {
        'RC_SCENES': '0', 'RC_HERO_AT': '214.75,295.50,305.98,-1.5708',
        'RC_QA_TICKS': '1400', 'RC_QA_CAPTURE_EVERY': '28', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': """
            walk 214.75 293.25 305.98;
            walk 214.75 291.50 305.98;
            wait cave-complete 250 flag-bit 154 2
        """,
    }, {19}),
    'grelbin-ice-field-bridge-control': (19, {
        'RC_HERO_AT': '215.8677,280.7181,306.0625,1.6274',
        'RC_GIVE_ITEMS': '2,51',
        'RC_QA_TICKS': '4000', 'RC_QA_CAPTURE_EVERY': '56', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': (
            'wait grelbin-bridge-panel-ready 600 playable 19;'
            'walk 216.37 280.29 306.05;'
            'pad 0-6:press TRIANGLE,15:stick 0 0;'
            'hack grelbin-bridge-hacker-solved 1480 actor 0b29 198 8;'
            'wait grelbin-bridge-panel-controls-return 750 playable 19;'
            'walk 214.5 278.05 305.797;walk 214.395 277.17 305.797;'
            'wait grelbin-west-riser-raised 700 actor 1271 1248 4;'
            'wait grelbin-northwest-riser-raised 100 actor 1271 1249 4;'
            'wait grelbin-north-riser-raised 100 actor 1271 1250 4;'
            'wait grelbin-east-riser-raised 100 actor 1271 1251 4'
        ),
    }, {19}),
    'museum-exhibit-camera-near': (21, {
        'RC_SCENES': '0', 'RC_HERO_AT': '255.29175,249.48595,72.375,1.3471262',
        'RC_QA_TICKS': '190', 'RC_QA_CAPTURE_EVERY': '12',
        'RC_PLAY_SCRIPT': '189:stick 0 0',
    }, {21}),
    'museum-exhibit-camera-side': (21, {
        'RC_SCENES': '0', 'RC_HERO_AT': '257.871,250.40718,72.375,1.4817251',
        'RC_QA_TICKS': '190', 'RC_QA_CAPTURE_EVERY': '12',
        'RC_PLAY_SCRIPT': '189:stick 0 0',
    }, {21}),
    'jamming-array-first-crank': (26, {
        'RC_SCENES': '0', 'RC_QA_TICKS': '2600', 'RC_QA_CAPTURE_EVERY': '25', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '0118,0a79', 'RC_MOBY_TRACE_EVERY': '24', 'RC_MOBY_PV': '30,34,38',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'jamming-array-first-crank.txt'),
    }, {26}),
    'jamming-array-three-transponders': (26, {
        'RC_QA_TICKS': '5200', 'RC_QA_CAPTURE_EVERY': '85', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'jamming-array-three-transponders.txt'),
    }, {26}),
    'jamming-array-west-pads': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '445.61795,174.55524,500.1682,1.8',
        'RC_QA_TICKS': '2500', 'RC_QA_CAPTURE_EVERY': '36', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'jamming-array-west-pads.txt'),
    }, {26}),
    'jamming-array-west-entry': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '479.5492,177.5144,499.96985,-2.3',
        'RC_QA_TICKS': '2500', 'RC_QA_CAPTURE_EVERY': '24', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'jamming-array-west-entry.txt'),
    }, {26}),
    'jamming-array-north-pads': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '516.1633,225.3474,500.0084,-.7',
        'RC_GIVE_ITEMS': '10,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '3200', 'RC_QA_CAPTURE_EVERY': '24', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'jamming-array-north-pads.txt'),
    }, {26}),
    'jamming-array-east-pad': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '525.29297,200.44505,483.3813,-2.39',
        'RC_QA_TICKS': '2400', 'RC_QA_CAPTURE_EVERY': '20', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'jamming-array-east-pad.txt'),
    }, {26}),
    **{f'jamming-array-pad-{side}': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '445.61795,174.55524,500.1682,1.8',
        'RC_QA_TICKS': '420', 'RC_QA_CAPTURE_EVERY': '12', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': (
            'walk-sphere 447.52 171.78 500.53; run-sphere 444.76 176.66 500.03;'
            f'pad 0-34:press CROSS,0-14:stick 0 -1,24-54:stick {x} 0,250:stick 0 0'
        ),
    }, {26}) for side, x in (('left', -1), ('neutral', 0), ('right', 1))},
    'jamming-array-help-and-overview': (26, {
        'RC_SCENES': '0', 'RC_QA_TICKS': '1560', 'RC_QA_CAPTURE_EVERY': '12', 'RC_QA_JOURNEY': '1',
        'RC_PLAY_SCRIPT': (
            '120:press TRIANGLE,200:press SELECT,215-240:stick .65 0,250-265:rstick 0 -.65,280:press SELECT,'
            '450:press R3,530:press TRIANGLE,1430:press TRIANGLE,1500:stick 0 0'
        ),
    }, {26}),
    'jamming-array-sky-pan': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '445.61795,174.55524,500.1682,1.8',
        'RC_QA_TICKS': '420', 'RC_QA_CAPTURE_FROM': '88', 'RC_QA_CAPTURE_EVERY': '4', 'RC_QA_JOURNEY': '1',
        'RC_PLAY_SCRIPT': '70:press TRIANGLE,148-180:rstick 0.62 -0.50,274-315:rstick -0.72 0.10,419:stick 0 0',
    }, {26}),
    'jamming-array-east-return': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '559.9678,201.6229,502.83926,-1.57',
        'RC_GRAVITY_AT': '500,200,500',
        'RC_QA_TICKS': '1000', 'RC_QA_CAPTURE_EVERY': '28', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': (
            'wait array-east-return-playable 600 playable 26;'
            'jump-sphere 559.9375 205.66 502.54 1.25 high;'
            'jump-sphere 528.75 207.95 500.95 2.45 high;'
            'wait array-east-core-returned 155 location 528.75 207.95 500.95 2.6'
        ),
    }, {26}),
    'jamming-array-fourth-transponder': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '445.45,224.78,499.63,1.11',
        'RC_GIVE_ITEMS': '10,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '8500', 'RC_QA_CAPTURE_EVERY': '28', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '0118,0a79', 'RC_MOBY_TRACE_EVERY': '20', 'RC_MOBY_PV': '34,48',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'jamming-array-fourth-transponder.txt'),
    }, {26}),
    'jamming-array-west-to-fourth': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '445.61795,174.55524,500.1682,1.8',
        'RC_GIVE_ITEMS': '10,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '5500', 'RC_QA_CAPTURE_EVERY': '28', 'RC_QA_JOURNEY': '1',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'jamming-array-west-to-fourth.txt'),
    }, {26}),
    'jamming-array-north-crank': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '474.91,265.42,500,3.0',
        'RC_GIVE_ITEMS': '10,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '4400', 'RC_QA_CAPTURE_EVERY': '22', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '0118,0a79,0c8e', 'RC_MOBY_TRACE_EVERY': '18', 'RC_MOBY_PV': '34,48',
        'RC_QA_ROUTE': read_route(HERE / 'qa_routes' / 'jamming-array-north-crank.txt'),
    }, {26}),
    'jamming-array-spinner-knockback': (26, {
        'RC_SCENES': '0', 'RC_HERO_AT': '474.91,265.42,500,3.0',
        'RC_GIVE_ITEMS': '10,30', 'RC_ITEM_ROWS': '30:60',
        'RC_QA_TICKS': '1150', 'RC_QA_CAPTURE_EVERY': '12', 'RC_QA_JOURNEY': '1',
        'RC_MOBY_TRACE': '0c8e', 'RC_MOBY_TRACE_EVERY': '6',
        'RC_QA_ROUTE': 'fight north-crank-guard-111 1100 0c8e actor 0c8e 111 253',
    }, {26}),
}


BRANCHES['dobbo-to-hrugis'] = (9, {
    **BRANCHES['dobbo-transmission-purchase'][1],
    'RC_QA_TICKS': '32000',
    'RC_QA_ROUTE': BRANCHES['dobbo-transmission-purchase'][1]['RC_QA_ROUTE'] + ';' + read_route(
        HERE / 'qa_routes' / 'dobbo-to-hrugis.txt'),
}, {9, 10})


def hoverbike_milestones(level):
    # The trace emits pvar words as integers. Speed 0.125 is 0x3e000000 as float32.
    driving = dict(event='actor', level=level, moby_class='0x0bbc', state=2, drawn=1, pvar_394=0)
    return [
        dict(label='race track terrain loaded', match=dict(event='progress', level=level, variant=1)),
        dict(label='Ratchet mounts the hoverbike', match=dict(event='actor', level=level, moby_class='0x0bbc', state=2)),
        dict(label='race selection opens on the track', match=dict(event='view', level=level, state=49, variant=1)),
        dict(label='starting countdown advances', match=dict(event='actor', level=level, moby_class='0x0bbc', state=2),
             minimum=dict(pvar_394=1), maximum=dict(pvar_394=149)),
        dict(label='hoverbike accelerates after the countdown', match=driving, minimum=dict(pvar_30c=0x3e000000)),
        dict(label='hoverbike progresses down the first straight', match=driving,
             minimum=dict(pvar_30c=0x3e000000, pvar_318=4), maximum=dict(pvar_318=40)),
    ]


MILESTONES = {
    'maktar-west-ladder': [
        dict(label='Ratchet lands on the upper walkway',
             match=dict(event='route_gate', level=2, label='maktar-upper-ledge')),
        dict(label='Ratchet clears the last guard at the shaft entrance',
             match=dict(event='route_gate', level=2, label='west-shaft-guard-467')),
        dict(label='Ratchet reaches the top of the wall-jump shaft',
             match=dict(event='route_gate', level=2, label='wall-shaft-complete')),
    ],
    'endako-vendor-close': [
        dict(label='Ratchet can walk after the shop closes',
             match=dict(event='route_gate', level=3, label='endako-control-back')),
    ],
    'endako-rescue-from-arrival': [
        dict(label='the rescue advances the native mission',
             match=dict(event='objective', level=3, row=0, done=True, initial=False)),
        dict(label='the Electrolyzer repair makes Clank playable',
             match=dict(event='objective', level=3, row=1, done=True, initial=False)),
        dict(label='Clank punches with his own animation after the repair', match=dict(event='view', level=3, state=77)),
        dict(label='both Microbots open the door', match=dict(event='route_gate', level=3, label='microbots-open-exit')),
        dict(label='Clank frees Ratchet', match=dict(event='objective', level=3, row=2, done=True, initial=False)),
    ],
    'endako-gunship-flyby': [
        dict(label='the gunship flies past and opens its mission',
             match=dict(event='route_gate', level=3, label='endako-gunship-flyby-seen')),
    ],
    'endako-gunship': [
        dict(label='the native gunship scene starts', match=dict(event='route_gate', level=3, label='endako-gunship-start')),
        dict(label='the gunship enters its dying animation', match=dict(event='actor', level=3, moby_class='0x0c8a', state=14)),
        dict(label='the gunship defeat completes its native mission',
             match=dict(event='objective', level=3, row=4, played_level=3, done=True, initial=False)),
        dict(label='the gunship sets its defeat flag', match=dict(event='route_gate', level=3, label='endako-gunship-defeated')),
        dict(label='the teleporter sends Ratchet to the apartment', match=dict(event='route_gate', level=3, label='endako-apartment-arrival')),
        dict(label='the native apartment mission completes', match=dict(event='objective', level=3, row=3, done=True, initial=False)),
        dict(label='the scene awards Ratchet the Swingshot', match=dict(event='item', level=3, item=13)),
        dict(label='the scene awards Ratchet the Grind Boots', match=dict(event='item', level=3, item=20)),
        dict(label='control returns after the apartment scene', match=dict(event='route_gate', level=3, label='endako-after-apartment')),
    ],
    'endako-aimed-lancer': [
        dict(label='the native gunship scene starts', match=dict(event='route_gate', level=3, label='endako-gunship-start')),
        dict(label='the Heavy Lancer takes down the gunship',
             match=dict(event='route_gate', level=3, label='endako-gunship-dying')),
        dict(label='the gunship sets its defeat flag', match=dict(event='route_gate', level=3, label='endako-gunship-defeated')),
    ],
    'endako-first-person-swingshot': [
        dict(label='Ratchet aims the Swingshot in first person',
             match=dict(event='view', level=3, state=0x1d)),
        dict(label='the Swingshot fires at the elevated anchor',
             match=dict(event='view', level=3, state=0x23)),
        dict(label='the Swingshot reaches the roof above the terrace',
             match=dict(event='route_gate', level=3, label='endako-first-person-swing-landing')),
    ],
    'siberius-gunship': [
        dict(label='the native Siberius gunship scene starts',
             match=dict(event='route_gate', level=7, label='siberius-gunship-intro')),
        dict(label='defeating the gunship completes the Siberius objective',
             match=dict(event='objective', level=7, row=0, done=True, initial=False)),
        dict(label='Ratchet regains control on Tabora', match=dict(event='route_gate', level=8, label='tabora-arrival')),
    ],
    'jamming-array-three-transponders': [
        dict(label='the first transponder is destroyed',
             match=dict(event='route_gate', level=26, label='first-transponder-destroyed')),
        dict(label='the second transponder is destroyed',
             match=dict(event='route_gate', level=26, label='second-transponder-destroyed')),
        dict(label='Ratchet defeats the spinner by the third crank',
             match=dict(event='route_gate', level=26, label='third-crank-spinner-down')),
        dict(label='the third transponder is destroyed',
             match=dict(event='route_gate', level=26, label='third-transponder-destroyed')),
    ],
    'jamming-array-west-pads': [
        dict(label='Ratchet lands on the second western pad',
             match=dict(event='route_gate', level=26, label='array-second-outer-platform')),
        dict(label='Ratchet lands on the next western pad',
             match=dict(event='route_gate', level=26, label='array-next-outer-platform')),
    ],
    **{f'jamming-array-pad-{side}': [
        dict(label='the same launch begins before the stick correction',
             match=dict(event='view', level=26, tick=156, state=0x81),
             position=dict(at=[440.8, 176.2, 499.8], radius=1.2)),
        dict(label=f'the {side} stick input gives the expected airborne path',
             match=dict(event='view', level=26, tick=216, state=0x81),
             position=dict(at=point, radius=1.2)),
    ] for side, point in (
        ('left', [419.92, 168.31, 495.49]),
        ('neutral', [419.37, 169.69, 499.16]),
        ('right', [419.15, 170.15, 503.08]),
    )},
    'jamming-array-help-and-overview': [
        # Device renders can sample a tick on either side of the local capture.
        dict(label='the transponder instructions appear',
             match=dict(event='view', level=26, help_slot=0x1c), minimum=dict(tick=72), maximum=dict(tick=96)),
        dict(label='the transponder instructions stay dismissed after Triangle',
             match=dict(event='view', level=26, help_slot=-1), minimum=dict(tick=175), maximum=dict(tick=199)),
        dict(label='Select opens the overhead camera',
             match=dict(event='view', level=26, array_overview=True),
             minimum=dict(tick=201, eye_height=80.0), maximum=dict(tick=240)),
        dict(label='Select closes the overview and returns the gameplay camera',
             match=dict(event='view', level=26, array_overview=False),
             minimum=dict(tick=281), maximum=dict(tick=315, eye_height=8.0)),
        dict(label='R3 also opens the overhead camera',
             match=dict(event='view', level=26, array_overview=True), minimum=dict(tick=451), maximum=dict(tick=474)),
        dict(label='Triangle closes the overview',
             match=dict(event='view', level=26, array_overview=False), minimum=dict(tick=531), maximum=dict(tick=564)),
        dict(label='the map help appears and stays dismissed after Triangle',
             match=dict(event='view', level=26, help_slot=0xc), minimum=dict(tick=1390), maximum=dict(tick=1420)),
        dict(label='no help panel has reopened after dismissing the map help',
             match=dict(event='view', level=26, help_slot=-1), minimum=dict(tick=1515), maximum=dict(tick=1552)),
    ],
    'jamming-array-fourth-transponder': [
        dict(label='Ratchet fully turns the fourth crank',
             match=dict(event='route_gate', level=26, label='fourth-crank-complete')),
        dict(label='the fourth transponder is destroyed',
             match=dict(event='route_gate', level=26, label='fourth-node-destroyed')),
    ],
    'jamming-array-north-crank': [
        dict(label='Ratchet defeats the north crank guard',
             match=dict(event='route_gate', level=26, label='north-crank-guard-111')),
        dict(label='Ratchet engages the north crank',
             match=dict(event='route_gate', level=26, label='north-crank-held')),
        dict(label='Ratchet fully turns the north crank',
             match=dict(event='route_gate', level=26, label='north-crank-complete')),
        dict(label='the north transponder is destroyed',
             match=dict(event='route_gate', level=26, label='north-transponder-destroyed')),
    ],
    'jamming-array-north-pads': [
        dict(label='Ratchet lands on the middle platform from the inner launch pad',
             match=dict(event='route_gate', level=26, label='array-north-middle-pad')),
        dict(label='Ratchet lands on the north tower from the middle platform',
             match=dict(event='route_gate', level=26, label='array-north-tower-landed')),
        dict(label='Ratchet can walk forward on the north tower deck',
             match=dict(event='route_gate', level=26, label='array-north-deck-walked')),
    ],
    'jamming-array-east-pad': [
        dict(label='Ratchet lands on the east tower’s outer deck',
             match=dict(event='route_gate', level=26, label='array-east-front-deck')),
        dict(label='Ratchet can walk up the first stairs after landing',
             match=dict(event='route_gate', level=26, label='array-east-first-stairs')),
    ],
    'jamming-array-spinner-knockback': [
        dict(label='the north crank guard enters its attack',
             match=dict(event='actor', level=26, moby_class='0x0c8e', index=103, state=6)),
        dict(label='Ratchet defeats the guard',
             match=dict(event='route_gate', level=26, label='north-crank-guard-111')),
    ],
    'aranos-opening-ladder': [
        dict(label='grounded above the first lift', match=dict(event='route_step', level=0, index=1)),
        dict(label='checkpoint above the lift activated', match=dict(event='checkpoint', level=0)),
        dict(label='Ratchet grabs and climbs the ladder', match=dict(event='ledge_climb', level=0)),
        dict(label='grounded above the ladder', match=dict(event='route_step', level=0, index=5)),
        dict(label='grounded above the second lift', match=dict(event='route_step', level=0, index=23)),
        dict(label='second Aranos checkpoint activated', match=dict(event='progress', level=0, checkpoint=83)),
    ],
    'aranos-travel': [
        dict(label='play resumes on Oozla', match=dict(event='progress', level=1)),
    ],
    'oozla-swamp': [
        dict(label='swamp scientist treads water',
             match=dict(event='actor', level=1, moby_class='0x0b1a', pvar_50=1, drawn=1, seq=2), distinct='frame'),
        dict(label='swamp scientist approach', match=dict(event='waypoint', index=0, level=1)),
        dict(label='swamp scientist dives away',
             match=dict(event='actor', level=1, moby_class='0x0b1a', pvar_50=1, drawn=1, seq=3, state=2), distinct='frame'),
        dict(label='grounded on the floating bridge', match=dict(event='route_step', index=3, level=1)),
        dict(label='far swamp island reached', match=dict(event='route_step', index=6, level=1)),
        dict(label='third eastern bridge reached', match=dict(event='route_step', index=28, level=1)),
        dict(label='north shelf reached', match=dict(event='route_step', index=32, level=1)),
        dict(label='checkpoint lily reached', match=dict(event='route_step', index=47, level=1)),
        dict(label='swamp checkpoint activated', match=dict(event='progress', checkpoint=259, level=1)),
        dict(label='flower bank reached', match=dict(event='route_step', index=50, level=1)),
        dict(label='flower defeated and first platform rises',
             match=dict(event='actor', level=1, index=495, moby_class='0x0b07', state=2)),
        dict(label='second platform rises',
             match=dict(event='actor', level=1, index=496, moby_class='0x0b07', state=2)),
        dict(label='grounded on the first raised platform', match=dict(event='route_step', index=55, level=1)),
        dict(label='grounded on the second raised platform', match=dict(event='route_step', index=57, level=1)),
        dict(label='facility bank reached', match=dict(event='route_step', index=59, level=1)),
        dict(label='Dynamo checkpoint activated', match=dict(event='progress', checkpoint=258, level=1)),
        dict(label='grounded on the facility floor', match=dict(event='route_step', index=66, level=1)),
        dict(label='Dynamo pickup scene triggered', match=dict(event='actor', level=1, moby_class='0x0a95', state=2)),
        dict(label='Dynamo acquired', match=dict(event='item', item=36, level=1)),
        dict(label='Dynamo activates the first lift',
             match=dict(event='actor', level=1, index=618, moby_class='0x0cb5', state=2)),
        dict(label='first Dynamo lift rises',
             match=dict(event='actor', level=1, index=294, moby_class='0x0936', state=3)),
        dict(label='grounded on the raised lift', match=dict(event='route_step', index=75, level=1)),
        dict(label='first upper facility floor reached', match=dict(event='route_step', index=77, level=1)),
    ],
    'oozla-tractor-beam-sale': [
        dict(label='the seller introduces the Tractor Beam offer',
             match=dict(event='route_gate', level=1, label='introduced-to-tractor-beam-seller')),
        dict(label='the Tractor Beam purchase completes the native objective',
             match=dict(event='objective', level=1, row=1, played_level=1, done=True, initial=False)),
        dict(label='the seller charges 1000 bolts', match=dict(event='progress', level=1, bolt_delta=-1000)),
        dict(label='Ratchet receives the Tractor Beam and regains control',
             match=dict(event='route_gate', level=1, label='tractor-beam-ready')),
    ],
    'oozla-dynamo': [
        dict(label='first flower platform reached', match=dict(event='route_step', index=7, level=1)),
        dict(label='second flower platform reached', match=dict(event='route_step', index=9, level=1)),
        dict(label='facility bank reached', match=dict(event='route_step', index=11, level=1)),
        dict(label='Dynamo checkpoint activated', match=dict(event='progress', checkpoint=258, level=1)),
        dict(label='Dynamo approach triggers the pickup',
             match=dict(event='actor', moby_class='0x0a95', state=2, level=1)),
        dict(label='Dynamo acquired', match=dict(event='item', item=36, level=1)),
    ],
    'oozla-dynamo-gates': [
        dict(label='Dynamo acquired', match=dict(event='item', level=1, item=36)),
        dict(label='Dynamo activates the first lift', match=dict(event='actor', level=1, moby_class='0x0cb5', index=618, state=2)),
        dict(label='first lift raises Ratchet', match=dict(event='route_step', level=1, index=5)),
        dict(label='Dynamo activates the second lift', match=dict(event='actor', level=1, moby_class='0x0cb5', index=619, state=2)),
        dict(label='second lift raises Ratchet', match=dict(event='route_step', level=1, index=18)),
        dict(label='Dynamo activates the crossing platform', match=dict(event='actor', level=1, moby_class='0x0cb5', index=620, state=2)),
        dict(label='grounded beyond the crossing platform', match=dict(event='route_step', level=1, index=24)),
        dict(label='first conveyor extends', match=dict(event='actor', level=1, moby_class='0x0cb5', index=626, state=2)),
        dict(label='grounded on the first conveyor', match=dict(event='route_step', level=1, index=32)),
        dict(label='second conveyor extends', match=dict(event='actor', level=1, moby_class='0x0cb5', index=627, state=2)),
        dict(label='grounded on the second conveyor', match=dict(event='route_step', level=1, index=35)),
        dict(label='third conveyor extends', match=dict(event='actor', level=1, moby_class='0x0cb5', index=628, state=2)),
        dict(label='grounded on the third conveyor', match=dict(event='route_step', level=1, index=39)),
        dict(label='grounded on the far facility floor', match=dict(event='route_step', level=1, index=42)),
    ],
    'oozla-ambush': [
        dict(label='scientist visibly struggles',
             match=dict(event='actor', level=1, moby_class='0x0b1a', pvar_50=2, drawn=1, seq=4), distinct='frame'),
        dict(label='scientist reacts to the rescue',
             match=dict(event='actor', level=1, moby_class='0x0b1a', pvar_50=2, target_seq=11)),
        dict(label='scientist dives away',
             match=dict(event='actor', level=1, moby_class='0x0b1a', pvar_50=2, drawn=1, seq=3, state=2), distinct='frame'),
    ],
    'oozla-wrench-repeat': [
        dict(label=f'wrench throw {throw} {phase}', match=dict(event='actor', level=1, moby_class='0x0047', state=state))
        for throw in range(1, 4)
        for phase, state in (('launches', 10), ('returns', 11), ('reaches the hand', 0))
    ],
    'maktar-dock-lift': [
        dict(label='checkpoint active on the approach', match=dict(event='checkpoint', level=2)),
        dict(label='grounded at the lift base', match=dict(event='route_step', level=2, index=13)),
        dict(label='lift carries Ratchet to the upper floor', match=dict(event='route_step', level=2, index=14)),
        dict(label='grounded on the upper dock', match=dict(event='route_step', level=2, index=15)),
    ],
    'maktar-dock-ledge': [
        dict(label='grounded above the beveled ledge', match=dict(event='route_gate', level=2, label='dock-ledge-climbed')),
    ],
    'maktar-arena-entry': [
        dict(label='arena terrain section loaded', match=dict(event='progress', level=2, variant=1)),
        dict(label='arena checkpoint active', match=dict(event='checkpoint', level=2)),
        dict(label='arena opens its first combat wave', match=dict(event='actor', level=2, moby_class='0x0b59', state=8)),
        dict(label='Ratchet controllable inside the arena', match=dict(event='view', level=2, variant=1, mode=0, state=0)),
        dict(label='first gladiators enter the arena floor', match=dict(event='actor', level=2, moby_class='0x09ca', state=3)),
    ],
    'endako-swingshot': [
        dict(label='roof checkpoint activated', match=dict(event='progress', level=3, checkpoint=222)),
        dict(label='Swingshot awarded by the scene', match=dict(event='item', level=3, item=13)),
        dict(label='Swingshot aims at the anchor', match=dict(event='view', level=3, mode=0, state=0x23)),
        dict(label='Swingshot pulls Ratchet across', match=dict(event='view', level=3, mode=0, state=0x24)),
        dict(label='grounded on the far roof', match=dict(event='view', level=3, mode=0, state=0),
             minimum=dict(tick=520), maximum=dict(tick=570)),
        dict(label='swinging from the second anchor', match=dict(event='view', level=3, mode=0, state=0x2b)),
        dict(label='climbing onto the upper roof', match=dict(event='view', level=3, mode=0, state=0x1b)),
        dict(label='Swingshot hooks the bridge', match=dict(event='view', level=3, mode=0, state=0x8b)),
        dict(label='drawbridge lowers', match=dict(event='actor', level=3, index=325, moby_class='0x0995', state=3)),
        dict(label='grounded on the lowered bridge', match=dict(event='route_step', level=3, index=1)),
        dict(label='far transport pad reached', match=dict(event='route_step', level=3, index=3)),
        dict(label='grounded in the lower city', match=dict(event='route_step', level=3, index=5)),
    ],
    'endako-electrolyzer': [
        dict(label='Electrolyzer board opened', match=dict(event='view', level=3, mode=7)),
        dict(label='all nine Electrolyzer paths completed',
             match=dict(event='actor', level=3, index=263, moby_class='0x0896', state=5, pvar_11c=9)),
        dict(label='field controls restored', match=dict(event='view', level=3, mode=0)),
    ],
    'endako-clank-first-bridge': [
        dict(label='Micro Bots clear the bridge sentry',
             match=dict(event='route_gate', level=3, label='bridge-laser-sentry-cleared')),
        dict(label='Bridge Bot forms the first usable bridge',
             match=dict(event='route_gate', level=3, label='first-bridge-bot-crossing')),
        dict(label='Two Microbots reach the far side of the first bridge',
             match=dict(event='route_gate', level=3, label='first-bridge-microbots-across')),
        dict(label='Micro Bots clear the Lifter Bot approach',
             match=dict(event='route_gate', level=3, label='lift-sentry-cleared')),
        dict(label='Lifter Bot raises the block',
             match=dict(event='route_gate', level=3, label='lift-block-raised')),
    ],
    'endako-clank-rescue': [
        dict(label='Bridge Bot forms the second bridge',
             match=dict(event='route_gate', level=3, label='second-bridge-bot-crossing')),
        dict(label='both guards are cleared from the Micro Bot slot',
             match=dict(event='route_gate', level=3, label='microbot-slot-ready')),
        dict(label='Two Microbots reach the platform with the final slot',
             match=dict(event='route_gate', level=3, label='second-bridge-microbots-across')),
        dict(label='Micro Bots open the exit',
             match=dict(event='route_gate', level=3, label='microbots-open-exit')),
        dict(label='Clank rescue objective completes',
             match=dict(event='objective', level=3, row=2, played_level=3, done=True, initial=False)),
        dict(label='field controls restored after the rescue',
             match=dict(event='route_gate', level=3, label='ratchet-playable-after-rescue')),
    ],
    'endako-travel-pad-handoff': [
        dict(label='the ship opens the galaxy map',
             match=dict(event='route_gate', level=3, label='endako-travel-menu')),
        dict(label='closing the map returns to native play',
             match=dict(event='route_gate', level=3, label='endako-return-to-pad')),
    ],
    'wupash-to-maktar': [
        dict(label='Wupash fight ends and Maktar becomes playable',
             match=dict(event='route_gate', level=2, label='wupash-defeated')),
    ],
    'notak-wharf': [
        dict(label='the wharf investigation opens in the tunnel',
             match=dict(event='route_gate', level=6, label='notak-wharf-objective-open')),
        dict(label='Ratchet reaches the far ledge above the frozen pool',
             match=dict(event='route_gate', level=6, label='notak-wharf-first-ledge')),
        dict(label='Ratchet crosses the upper dock gap with the Heli-Pack',
             match=dict(event='route_gate', level=6, label='notak-dock-across-gap')),
        dict(label='the wharf lift carries Ratchet to the rooftop',
             match=dict(event='route_gate', level=6, label='notak-wharf-lift-top')),
        dict(label='Investigate Wharf Area completes in the native mission list',
             match=dict(event='objective', level=6, row=2, played_level=6, done=True, initial=False)),
        dict(label='the wharf story scene plays',
             match=dict(event='route_gate', level=6, label='notak-wharf-scene-played')),
        dict(label='Ratchet regains field controls',
             match=dict(event='route_gate', level=6, label='notak-wharf-field-controls')),
    ],
    'notak-promenade-boost': [
        dict(label='collecting the Nanotech Boost completes the native Promenade objective',
             match=dict(event='objective', level=6, row=3, done=True, initial=False)),
    ],
    'barlow-western-path': [
        dict(label='second Saur Beast falls',
             match=dict(event='route_gate', level=4, label='second-saur-beast')),
        dict(label='western path riders fall',
             match=dict(event='route_gate', level=4, label='western-path-second-rider')),
    ],
    'barlow-fire-ring-door': [
        dict(label='the guards’ gate lowers', match=dict(event='route_gate', level=4, label='fire-ring-gate-lowered')),
        dict(label='Ratchet passes through the fire-ring door',
             match=dict(event='route_gate', level=4, label='traversed-fire-ring-door')),
    ],
    'barlow-native-tribesmen': [
        dict(label='the victory flyby finishes after the arena ambush',
             match=dict(event='route_gate', level=4, label='barlow-ambush-victory-flyby')),
        dict(label='Ratchet crosses the bridge to Gadgetron',
             match=dict(event='route_gate', level=4, label='barlow-gadgetron-bridge-crossed')),
        dict(label='the game completes Battle the native tribesmen',
             match=dict(event='objective', level=4, row=6, done=True, initial=False)),
        dict(label='the game returns control after the Gadgetron cutscene',
             match=dict(event='route_gate', level=4, label='barlow-gadgetron-control-return')),
    ],
    'barlow-machinery-wheel': [
        dict(label='the first wheel carries Ratchet to its west side',
             match=dict(event='route_gate', level=4, label='barlow-first-wheel-opposite-side')),
        dict(label='Ratchet dismounts and walks on the upper dock',
             match=dict(event='route_gate', level=4, label='barlow-first-wheel-stable-west-dock')),
    ],
    'barlow-swingshot-ferry-summon': [
        dict(label='firing immediately after equipping the Swingshot summons the second ferry',
             match=dict(event='route_gate', level=4, label='barlow-second-ferry-summoned')),
        dict(label='Ratchet lands aboard the summoned ferry',
             match=dict(event='route_gate', level=4, label='barlow-second-ferry-aboard')),
        dict(label='The ferry carries Ratchet to the far dock',
             match=dict(event='route_gate', level=4, label='barlow-second-ferry-ridden')),
        dict(label='Ratchet dismounts on the far bank',
             match=dict(event='route_gate', level=4, label='barlow-second-ferry-far-bank')),
    ],
    'barlow-water-tunnel': [
        dict(label='Ratchet swims through the submerged bends',
             match=dict(event='route_gate', level=4, label='barlow-through-second-bend')),
        dict(label='Ratchet swims past the submerged exit',
             match=dict(event='route_gate', level=4, label='barlow-underwater-exit')),
        dict(label='Ratchet clears the ledge from deep water',
             match=dict(event='route_gate', level=4, label='barlow-tunnel-dry-landing')),
        dict(label='Ratchet walks through the exit after surfacing',
             match=dict(event='route_gate', level=4, label='barlow-beyond-water-tunnel')),
    ],
    'barlow-first-two-machinery-hooks': [
        dict(label='Ratchet lands across the first gap',
             match=dict(event='route_gate', level=4, label='barlow-first-machinery-hook-crossed')),
        dict(label='Ratchet lands across the second gap',
             match=dict(event='route_gate', level=4, label='barlow-second-machinery-hook-crossed')),
    ],
    'barlow-machinery-swing-transfer': [
        dict(label='Ratchet boards a platform on the second wheel',
             match=dict(event='route_gate', level=4, label='barlow-second-wheel-ground-contact')),
        dict(label='the second wheel carries Ratchet to the Swingshot approach',
             match=dict(event='route_gate', level=4, label='barlow-second-wheel-at-swing-stop')),
        dict(label='Ratchet keeps enough momentum to transfer between the anchors and land',
             match=dict(event='route_gate', level=4, label='barlow-swing-transfer-dry-landing')),
        dict(label='Ratchet walks beyond the Swingshot landing',
             match=dict(event='route_gate', level=4, label='barlow-past-second-wheel-swing')),
    ],
    'barlow-upper-water-tunnel': [
        dict(label='Ratchet dives below the second pool and enters the deep passage',
             match=dict(event='route_gate', level=4, label='barlow-upper-pool-bottom')),
        dict(label='Ratchet swims past the bend below the second pool',
             match=dict(event='route_gate', level=4, label='barlow-upper-passage-crossed')),
        dict(label='Ratchet lands on the dry path beyond the upper tunnel',
             match=dict(event='route_gate', level=4, label='barlow-upper-tunnel-dry')),
        dict(label='Ratchet walks to the next swing approach',
             match=dict(event='route_gate', level=4, label='barlow-upper-swing-runup')),
    ],
    'barlow-third-wheel-ferry': [
        dict(label='Ratchet transfers across six anchors and lands on the wheel',
             match=dict(event='route_gate', level=4, label='barlow-third-wheel-aboard')),
        dict(label='the wheel carries Ratchet to the ferry approach',
             match=dict(event='route_gate', level=4, label='barlow-third-wheel-reaches-ferry-side')),
        dict(label='Ratchet jumps aboard the summoned ferry',
             match=dict(event='route_gate', level=4, label='barlow-third-ferry-aboard')),
        dict(label='the ferry carries Ratchet to the far dock',
             match=dict(event='route_gate', level=4, label='barlow-third-ferry-ride-completed')),
        dict(label='Ratchet dismounts and continues on foot',
             match=dict(event='route_gate', level=4, label='barlow-third-ferry-dismounted')),
    ],
    'barlow-ruined-machinery': [
        dict(label='the ruined machinery objective completes',
             match=dict(event='objective', level=4, row=3, done=True, initial=False)),
        dict(label='the room sets the native exploration flag',
             match=dict(event='route_gate', level=4, label='barlow-ruined-room-found')),
        dict(label='the frozen figure is freed',
             match=dict(event='objective', level=4, row=4, done=True, initial=False)),
        dict(label='the seller plays the native cutscene',
             match=dict(event='route_gate', level=4, label='barlow-frozen-figure-scene')),
    ],
    'barlow-thermanator-purchase': [
        dict(label='buying the Thermanator completes the objective',
             match=dict(event='objective', level=4, row=5, done=True, initial=False)),
        dict(label='the seller charges the 1000-bolt price',
             match=dict(event='progress', level=4, bolt_delta=-1000)),
        dict(label='the seller plays the native sale cutscene',
             match=dict(event='route_gate', level=4, label='barlow-thermanator-sale-scene')),
        dict(label='the Thermanator is present in the inventory',
             match=dict(event='route_gate', level=4, label='barlow-thermanator-received')),
    ],
    'barlow-hoverbike-entry': [
        dict(label='bike repair board opened', match=dict(event='view', level=4, mode=7)),
        dict(label='bike repair puzzle solved',
             match=dict(event='actor', level=4, moby_class='0x0896', state=5, pvar_11c=9)),
        dict(label='bike repair scene plays', match=dict(event='view', level=4, mode=2)),
        dict(label='field controls restored', match=dict(event='view', level=4, mode=0)),
    ] + hoverbike_milestones(4),
    'barlow-hoverbike-race': [
        dict(label='Ratchet wins the first hoverbike race',
             match=dict(event='route_gate', level=4, label='barlow-first-race-won')),
        dict(label='the Desert Rider unlocks Feltzin after the win',
             match=dict(event='objective', level=4, row=2, done=True, initial=False)),
    ],
    'tabora-canyon': [
        dict(label='first canyon gap crossed', match=dict(event='route_step', level=8, index=6)),
        dict(label='grounded above the first high jump', match=dict(event='route_step', level=8, index=11)),
        dict(label='long jump across the magma channel', match=dict(event='route_step', level=8, index=32)),
        dict(label='grounded on the upper canyon platform', match=dict(event='route_step', level=8, index=34)),
    ],
    'tabora-canyon-shelf': [
        dict(label='the outer lava gap is crossed', match=dict(event='route_gate', level=8, label='tabora-lava-gap-crossed')),
        dict(label='Ratchet reaches the higher shelf', match=dict(event='route_gate', level=8, label='tabora-higher-tunnel-shelf')),
    ],
    'tabora-wrench-upgrade': [
        dict(label='the wrench-upgrade scene starts', match=dict(event='route_gate', level=8, label='tabora-wrench-scene')),
        dict(label='the native wrench reward completes', match=dict(event='route_gate', level=8, label='tabora-wrench-awarded')),
        dict(label='Ratchet walks out of the wrench room', match=dict(event='route_gate', level=8, label='tabora-wrench-room-west-door')),
    ],
    'tabora-first-swingshot': [
        dict(label='Ratchet swings from the authored cavern hook', match=dict(event='view', level=8, state=43)),
        dict(label='Ratchet deploys the Heli-Pack after releasing', match=dict(event='view', level=8, state=8)),
        dict(label='Ratchet lands across the lava', match=dict(event='route_gate', level=8, label='tabora-across-first-hook')),
    ],
    'tabora-native-tunnel-exit': [
        dict(label='Ratchet lands past the first cavern hook',
             match=dict(event='route_gate', level=8, label='tabora-across-first-hook')),
        dict(label='Ratchet swings from the second cavern hook', match=dict(event='view', level=8, state=43)),
        dict(label='Ratchet glides toward the cavern exit', match=dict(event='view', level=8, state=8)),
        dict(label='the transporter awards the native Dobbo coordinates',
             match=dict(event='objective', level=8, row=1, done=True, initial=False)),
        dict(label='the lift carries Ratchet up into the desert', match=dict(event='route_gate', level=8, label='tabora-desert-arrival')),
    ],
    'tabora-first-hook-to-mystic': [
        dict(label='Ratchet lands across the first hook', match=dict(event='route_gate', level=8, label='tabora-across-first-hook')),
        dict(label='the tunnel transporter awards the Dobbo coordinates',
             match=dict(event='objective', level=8, row=1, done=True, initial=False)),
        dict(label='Ratchet finds the Mystic after crossing the desert shelf',
             match=dict(event='objective', level=8, row=2, done=True, initial=False)),
        dict(label='the Mystic scene returns control to Ratchet',
             match=dict(event='route_gate', level=8, label='tabora-mystic-story-finished')),
    ],
    'tabora-desert-crystal': [
        dict(label='the lift arrives in the desert', match=dict(event='route_gate', level=8, label='tabora-desert-arrival')),
        dict(label='Ratchet reaches the desert formation', match=dict(event='route_gate', level=8, label='tabora-desert-crystal-approach')),
        dict(label='the formation stays visible after the terrain swap',
             match=dict(event='actor', level=8, moby_class='0x096a', index=246, state=1, drawn=1)),
    ],
    'tabora-crystal-pickup': [
        dict(label='the cave exit loads the desert', match=dict(event='route_gate', level=8, label='tabora-desert-arrival')),
        dict(label='the Lancer breaks the formation', match=dict(event='route_gate', level=8, label='tabora-first-formation-broken')),
        dict(label='Ratchet’s crystal count increases', match=dict(event='route_gate', level=8, label='tabora-first-crystal-picked-up')),
    ],
    'tabora-crystal-trade-bridge': [
        dict(label='Ratchet collects ten crystals in the dunes',
             match=dict(event='route_gate', level=8, label='tabora-crystal-10')),
        dict(label='the Mystic’s ship repair objective completes',
             match=dict(event='objective', level=8, row=3, played_level=8, done=True, initial=False)),
        dict(label='play resumes after the Mystic repairs the ship',
             match=dict(event='route_gate', level=8, label='tabora-ship-repaired')),
    ],
    'tabora-lava-glide': [
        dict(label='Ratchet lands on the far side of the lava gap',
             match=dict(event='route_gate', level=8, label='tabora-glider-chamber-approach')),
    ],
    'tabora-glider-pickup': [
        dict(label='Ratchet brought the Swingshot into the room',
             match=dict(event='route_gate', level=8, label='tabora-glider-has-swingshot')),
        dict(label='the Glider scene starts', match=dict(event='route_gate', level=8, label='tabora-glider-scene')),
        dict(label='the Glider pickup completes Explore the Area',
             match=dict(event='objective', level=8, row=5, played_level=8, done=True, initial=False)),
        dict(label='the scene awards the Glider', match=dict(event='item', level=8, item=21)),
        dict(label='Ratchet can move with the Glider in his inventory',
             match=dict(event='route_gate', level=8, label='tabora-glider-control-returned')),
        dict(label='the Glider enters its launch dive', match=dict(event='route_gate', level=8, label='tabora-glider-dive')),
        dict(label='Ratchet reaches sustained flight', match=dict(event='route_gate', level=8, label='tabora-glider-airborne')),
    ],
    'dobbo-repair-generator': [
        dict(label='Ratchet destroys the gunship that crosses the launch path',
             match=dict(event='route_gate', level=9, label='dobbo-gunship-destroyed')),
        dict(label='Ratchet lands the Glider at the generator',
             match=dict(event='route_gate', level=9, label='dobbo-native-glider-landed')),
        dict(label='repairing the generator completes the native mission',
             match=dict(event='objective', level=9, row=3, done=True, initial=False)),
    ],
    'dobbo-thug-leader': [
        dict(label='Meeting the Mathematician completes the testing facility objective',
             match=dict(event='objective', level=9, row=0, played_level=22, done=True, initial=False)),
        dict(label='Ratchet takes the authored trip to Dobbo orbit',
             match=dict(event='route_gate', level=22, label='dobbo-orbit-arrival')),
        dict(label='The orbital fight gives Giant Clank health and ammunition',
             match=dict(event='giant_loadout', level=22), minimum=dict(hp=1, gun_ammo=1, special_ammo=1)),
        dict(label='Giant Clank defeats the Thug Leader',
             match=dict(event='route_gate', level=22, label='dobbo-thug-leader-defeated')),
        dict(label='the authored Dobbo objective completes on return',
             match=dict(event='objective', level=9, row=5, done=True, initial=False)),
        dict(label='the victory scene unlocks Joba and returns field controls',
             match=dict(event='route_gate', level=9, label='dobbo-victory-controls-return')),
        dict(label='the field camera returns to Ratchet after the victory scene',
             match=dict(event='view', level=9, mode=0), maximum=dict(eye_distance=8.0)),
    ],
    'dobbo-airborne-gun-camera': [
        dict(label='Giant Clank fires the first shots downward while the boss is outside the current view',
             match=dict(event='actor', level=22, moby_class='0x0100', pvar_18=-1),
             minimum=dict(tick=340), maximum=dict(tick=348)),
    ],
    'dobbo-orbit-return-camera': [
        dict(label='the first view on return to Dobbo is near Ratchet',
             match=dict(event='view', level=9, mode=0),
             position=dict(at=[487.15, 496.66, 423.1], radius=1.0),
             maximum=dict(tick=12, eye_distance=8.0)),
    ],
    'dobbo-transmission-purchase': [
        dict(label='Ratchet repairs the generator', match=dict(event='objective', level=9, row=3, done=True, initial=False)),
        dict(label='the seller plays the post-repair scene',
             match=dict(event='route_gate', level=9, label='dobbo-seller-power-restored-cutscene')),
        dict(label='the seller debits 10000 bolts', match=dict(event='progress', level=9, bolt_delta=-10000)),
        dict(label='the purchase unlocks Hrugis Cloud',
             match=dict(event='objective', level=9, row=4, done=True, initial=False)),
    ],
    'dobbo-to-hrugis': [
        dict(label='the purchase unlocks Hrugis Cloud',
             match=dict(event='objective', level=9, row=4, done=True, initial=False)),
        dict(label='the arriving ship completes the native Fizzwidget objective',
             match=dict(event='objective', level=10, row=0, done=True, initial=False)),
        dict(label='Ratchet can fly after meeting Fizzwidget',
             match=dict(event='route_gate', level=10, label='hrugis-native-flight-control')),
    ],
    'dobbo-pause-swingshot': [
        dict(label='the pause menu equips the Swingshot and returns field controls',
             match=dict(event='route_gate', level=9, label='dobbo-swingshot-equipped')),
    ],
    'dobbo-hover-pad-ride': [
        dict(label='the hover pad moves after Ratchet boards it',
             match=dict(event='route_gate', level=9, label='dobbo-hover-pad-started')),
        dict(label='the native hover pad reaches its upper stop',
             match=dict(event='route_gate', level=9, label='dobbo-hover-pad-arrived')),
        dict(label='Ratchet stays grounded on the pad at the upper stop',
             match=dict(event='route_gate', level=9, label='dobbo-rider-at-top')),
    ],
    'feltzin-cruiser-assault': [
        dict(label='the authored cruiser assault objective completes in Feltzin',
             match=dict(event='objective', level=5, row=0, played_level=5, done=True, initial=False)),
        dict(label='winning the cruiser assault unlocks Notak',
             match=dict(event='route_gate', level=5, label='feltzin-assault-victory')),
    ],
    'notak-transmission-purchase': [
        dict(label='the canal city search scene completes',
             match=dict(event='objective', level=6, row=0, done=True, initial=False)),
        dict(label='the transmission purchase unlocks Siberius',
             match=dict(event='objective', level=6, row=1, done=True, initial=False)),
        dict(label='the seller charges 6000 bolts', match=dict(event='progress', level=6, bolt_delta=-6000)),
    ],
    'notak-thermanator-freeze': [
        dict(label='the Thermanator loads and reaches its ready state',
             match=dict(event='route_gate', level=6, label='notak-thermanator-in-hand')),
        dict(label='the wharf water starts freezing after being shot',
             match=dict(event='route_gate', level=6, label='notak-wharf-water-freezes')),
        dict(label='the frozen pool supports Ratchet on foot',
             match=dict(event='route_gate', level=6, label='notak-standing-on-the-ice')),
    ],
    'hrugis-flight-after-intro': [
        dict(label='the native Hrugis intro plays', match=dict(event='route_gate', level=10, label='hrugis-intro')),
        dict(label='the ship camera keeps Ratchet in pilot state after input',
             match=dict(event='view', level=10, mode=0, ship=True, state=0x31), minimum=dict(tick=1200)),
    ],
    'hrugis-defense-carriers': [
        dict(label='the disposal facility defense objective completes in Hrugis',
             match=dict(event='objective', level=10, row=1, played_level=10, done=True, initial=False)),
        dict(label='destroying the defense carriers unlocks Joba',
             match=dict(event='route_gate', level=10, label='hrugis-defenses-disabled')),
    ],
    'gorn-capital-ship-assault': [
        dict(label='Ratchet remains piloting past the former forced reset',
             match=dict(event='view', level=15, mode=0, ship=True, state=0x31), minimum=dict(tick=32000)),
        dict(label='the Thug Fleet objective completes on Gorn',
             match=dict(event='objective', level=15, row=0, played_level=15, done=True, initial=False)),
        dict(label='defeating the fleet unlocks Snivelak',
             match=dict(event='route_gate', level=15, label='gorn-fleet-defeated')),
    ],
    'yeedil-receiver-chain': [
        dict(label='Ratchet possesses the first Receiver Bot',
             match=dict(event='route_gate', level=20, label='yeedil-first-receiver-possessed')),
        dict(label='the controlled Receiver Bot possesses its neighbour',
             match=dict(event='route_gate', level=20, label='yeedil-second-receiver-possessed')),
        dict(label='the second Receiver Bot activates the first forcefield switch',
             match=dict(event='route_gate', level=20, label='yeedil-first-forcefield-switch')),
    ],
    'yeedil-red-receiver': [
        dict(label='the controlled Receiver Bot captures the next bot through the red fence',
             match=dict(event='route_gate', level=20, label='yeedil-inner-receiver-possessed')),
        dict(label='the next Receiver Bot activates the second forcefield switch',
             match=dict(event='route_gate', level=20, label='yeedil-second-forcefield-switch')),
    ],
    'yeedil-swingshot-switch': [
        dict(label='the last Receiver Bot switch raises the Swingshot targets',
             match=dict(event='route_gate', level=20, label='yeedil-swingshot-targets-raised')),
        dict(label='control returns to Ratchet as the targets finish rising',
             match=dict(event='route_gate', level=20, label='yeedil-return-to-ratchet')),
    ],
    'yeedil-swingshot-crossing': [
        dict(label='control returns to Ratchet as the targets finish rising',
             match=dict(event='route_gate', level=20, label='yeedil-return-to-ratchet')),
        dict(label='Ratchet crosses both Swingshot targets and lands on the headquarters platform',
             match=dict(event='route_gate', level=20, label='yeedil-double-swingshot-landing')),
    ],
    'yeedil-receiver-combat': [
        dict(label='Ratchet takes over the Receiver Bot across the tank-room approach',
             match=dict(event='route_gate', level=20, label='yeedil-next-receiver-possessed')),
        dict(label='the possessed Receiver Bot defeats a Protopet with its gun',
             match=dict(event='route_gate', level=20, label='yeedil-west-first-protopet-defeated')),
    ],
    'yeedil-laboratory-teleporter': [
        dict(label='the first laboratory view is near Ratchet and covered by the fade',
             match=dict(event='view', level=20, variant=1, first_view_in_chunk=True, screen_transition=True),
             maximum=dict(eye_distance=8.0)),
        dict(label='Ratchet can leave the laboratory teleporter after the fade',
             match=dict(event='view', level=20, variant=1, screen_transition=False),
             position=dict(at=[746.83, 509.15, 376.64], radius=.7),
             maximum=dict(eye_distance=8.0)),
    ],
    'yeedil-laboratory-cinematic': [
        dict(label='entering the laboratory completes the headquarters objective',
             match=dict(event='objective', level=20, row=1, done=True, initial=False)),
        dict(label='the laboratory scenes return Ratchet to the boss approach',
             match=dict(event='route_gate', level=20, label='yeedil-laboratory-controls')),
    ],
    'yeedil-protopet-floors': [
        dict(label='the first arena floor breaks', match=dict(event='actor', level=20, moby_class='0x11e0', pvar_1858=1)),
        dict(label='the second arena floor breaks', match=dict(event='actor', level=20, moby_class='0x11e0', pvar_1858=2)),
        dict(label='Ratchet defeats the Protopet after both floor breaks',
             match=dict(event='route_gate', level=20, label='mutant-protopet-defeated')),
    ],
    'yeedil-final-boss-and-movies': [
        dict(label='the Protopet is defeated in the arena',
             match=dict(event='route_gate', level=20, label='mutant-protopet-defeated')),
        dict(label='the ending film starts', match=dict(event='route_gate', level=20, label='yeedil-ending-film')),
        dict(label='the epilogue film finishes',
             match=dict(event='route_gate', level=20, label='yeedil-epilogue-finished')),
    ],
    'joba-arena-entry': [
        dict(label='checkpoint active outside the arena', match=dict(event='progress', level=11, checkpoint=162)),
        dict(label='arena terrain section loaded', match=dict(event='progress', level=11, variant=1)),
        dict(label='arena opens its first combat wave', match=dict(event='actor', level=11, moby_class='0x0d8a', state=8)),
        dict(label='first fighter active inside the arena', match=dict(event='actor', level=11, moby_class='0x0df9', state=3)),
    ],
    'joba-gravity-boots': [
        dict(label='the arena opens its first combat wave', match=dict(event='route_gate', level=11, label='joba-first-wave-started')),
        dict(label='the native Megacorp Games objective completes', match=dict(event='objective', level=11, row=0, done=True, initial=False)),
        dict(label='Ratchet earns the Gravity Boots in the arena', match=dict(event='route_gate', level=11, label='joba-first-arena-prize')),
    ],
    'joba-upper-arena': [
        dict(label='Ratchet earns the Gravity Boots', match=dict(event='route_gate', level=11, label='joba-first-arena-prize')),
        dict(label='the second challenge launches Ratchet', match=dict(event='route_gate', level=11, label='joba-second-wave-started')),
        dict(label='Ratchet lands on the upper arena wall', match=dict(event='view', level=11, mode=0, state=0, magnetic=True)),
    ],
    'joba-infiltrator': [
        dict(label='the first challenge awards Gravity Boots', match=dict(event='route_gate', level=11, label='joba-first-arena-prize')),
        dict(label='the second challenge launches Ratchet', match=dict(event='route_gate', level=11, label='joba-second-wave-started')),
        dict(label='the native Infiltrator objective completes', match=dict(event='objective', level=11, row=2, done=True, initial=False)),
        dict(label='Ratchet earns the Infiltrator', match=dict(event='route_gate', level=11, label='joba-infiltrator-awarded')),
        dict(label='Ratchet returns from the arena', match=dict(event='route_gate', level=11, label='joba-arena-resort-playable')),
    ],
    'joba-levitator-purchase': [
        dict(label='Ratchet starts with the exact Levitator price',
             match=dict(event='progress', level=11, bolts=20000)),
        dict(label='the seller offers the Levitator after the introduction',
             match=dict(event='route_gate', level=11, label='joba-levitator-offered')),
        dict(label='the purchased Levitator completes the objective',
             match=dict(event='objective', level=11, row=1, done=True, initial=False)),
        dict(label='the seller charges the full 20,000 bolts',
             match=dict(event='progress', level=11, bolt_delta=-20000)),
        dict(label='the native purchase scene plays',
             match=dict(event='route_gate', level=11, label='joba-levitator-sale')),
        dict(label='Ratchet regains field control after the sale',
             match=dict(event='route_gate', level=11, label='joba-levitator-field')),
    ],
    'joba-hoverbike-entry': hoverbike_milestones(11),
    'joba-hoverbike-first-lap': [
        dict(label='Ratchet leaves the lower tunnel while racing',
             match=dict(event='route_gate', level=11, label='joba-tunnel-exit')),
        dict(label='The native hoverbike counter advances to lap two',
             match=dict(event='route_gate', level=11, label='joba-second-lap-started')),
    ],
    'joba-hoverbike-east-shortcut': [
        dict(label='Ratchet passes the moving divider in the east lane',
             match=dict(event='route_gate', level=11, label='joba-divider-east-lane')),
        dict(label='The east shortcut rejoins the track',
             match=dict(event='route_gate', level=11, label='joba-divider-shortcut-exit')),
        dict(label='Ratchet completes the lap after crossing the lower tunnel',
             match=dict(event='route_gate', level=11, label='joba-fast-lap-one-ended')),
    ],
    'joba-hoverbike-boosted-lap': [
        dict(label='Throttle after the countdown triggers the starting boost',
             match=dict(event='actor', level=11, moby_class='0x0bbc', index=299, state=2),
             minimum=dict(pvar_278=1)),
        dict(label='Ratchet collects the boost pickup on the opening straight',
             match=dict(event='actor', level=11, moby_class='0x0a99', index=203),
             minimum=dict(pvar_0=1)),
        dict(label='Ratchet uses the stored boost after the starting boost fades',
             match=dict(event='actor', level=11, moby_class='0x0bbc', index=299, state=2),
             minimum=dict(pvar_338=1)),
        dict(label='Ratchet clears the water bend on its outside lane',
             match=dict(event='route_gate', level=11, label='joba-east-bank-turn')),
        dict(label='Ratchet collects the boost after the water bend',
             match=dict(event='actor', level=11, moby_class='0x0a99', index=211),
             minimum=dict(pvar_0=1)),
        dict(label='The boosted run advances to lap two',
             match=dict(event='route_gate', level=11, label='joba-boosted-lap-two-start')),
    ],
    'joba-hoverbike-course': [
        dict(label='Ratchet takes the east shortcut past the divider on lap two',
             match=dict(event='route_gate', level=11, label='joba-second-east-divider-cleared')),
        dict(label='Ratchet clears the lower tunnel on lap two',
             match=dict(event='route_gate', level=11, label='joba-second-tunnel-east-exit'),
             maximum=dict(tick=7000)),
        dict(label='Ratchet rides outside the mine on the water bend',
             match=dict(event='route_gate', level=11, label='joba-second-pass-outer-mine')),
        dict(label='The native hoverbike counter advances to lap three',
             match=dict(event='route_gate', level=11, label='joba-third-lap-started')),
        dict(label='The native race reaches its finish state',
             match=dict(event='route_gate', level=11, label='joba-race-end')),
        dict(label='The native first-place flag is set',
             match=dict(event='route_gate', level=11, label='joba-native-first-place')),
        dict(label='The native mission records the race win',
             match=dict(event='objective', level=11, row=3, done=True, initial=False)),
        dict(label='Ratchet receives the Charge Boots',
             match=dict(event='item', level=11, item=54)),
        dict(label='Ratchet regains control after the reward',
             match=dict(event='route_gate', level=11, label='joba-native-return-to-control')),
    ],
    'todano-ship-ramp': [
        dict(label='ship-ramp ledge climb', match=dict(event='ledge_climb', level=12)),
        dict(label='grounded on the ship ramp', match=dict(event='route_step', level=12, index=0)),
    ],
    'todano-qwark-figure-exchange': [
        dict(label='the Armory Employee exchanges the figure for the reward',
             match=dict(event='objective', level=12, row=1, done=True, initial=False)),
        dict(label='the reward enters Ratchet’s inventory',
             match=dict(event='item', level=12, item=7)),
        dict(label='Ratchet regains control after the exchange',
             match=dict(event='route_gate', level=12, label='todano-figure-exchange-finished')),
    ],
    'todano-rocket-silo-hacker': [
        dict(label='controller input completes the native Hacker board',
             match=dict(event='route_gate', level=12, label='todano-silo-panel-solved')),
        dict(label='solving the panel opens the rocket silo forcefield',
             match=dict(event='route_gate', level=12, label='todano-silo-field-open')),
        dict(label='Ratchet regains control after the board closes',
             match=dict(event='route_gate', level=12, label='todano-silo-hacker-controls-return')),
    ],
    'todano-rocket-silo': [
        dict(label='the first Hacker panel opens the minefield',
             match=dict(event='route_gate', level=12, label='todano-silo-field-open')),
        dict(label='the second Hacker panel opens the exit passage',
             match=dict(event='route_gate', level=12, label='todano-silo-inner-panel-solved')),
        dict(label='The Sheepinator and the Boldan unlock complete the weapons facility',
             match=dict(event='objective', level=12, row=0, played_level=12, done=True, initial=False)),
        dict(label='Search the rocket silo completes',
             match=dict(event='objective', level=12, row=2, played_level=12, done=True, initial=False)),
        dict(label='Ratchet regains control after Boldan unlocks',
             match=dict(event='route_gate', level=12, label='todano-silo-control-returns')),
    ],
    'todano-interior-sheepinator': [
        dict(label='The Sheepinator pickup completes the interior objective',
             match=dict(event='objective', level=12, row=3, played_level=12, done=True, initial=False)),
        dict(label='Ratchet regains control after receiving the Sheepinator',
             match=dict(event='route_gate', level=12, label='todano-interior-control-returns')),
    ],
    'todano-interior-first-fence': [
        dict(label='the entrance opens the authored interior objective',
             match=dict(event='route_gate', level=12, label='todano-interior-discovered')),
        dict(label='Ratchet crosses the laser fence after moving the column into its beam',
             match=dict(event='route_gate', level=12, label='todano-first-fence-crossed')),
    ],
    'todano-interior-laser-room': [
        dict(label='Ratchet crosses the second laser fence',
             match=dict(event='route_gate', level=12, label='todano-second-laser-crossed')),
        dict(label='Ratchet crosses the third laser fence',
             match=dict(event='route_gate', level=12, label='todano-third-laser-crossed')),
        dict(label='Ratchet reaches the Inspector Bot’s security pad',
             match=dict(event='route_gate', level=12, label='todano-inspector-pad-reached')),
    ],
    'todano-interior-battery': [
        dict(label='the Tractor Beam grabs the battery',
             match=dict(event='route_gate', level=12, label='todano-battery-gripped')),
        dict(label='the Tractor Beam still holds the battery through the bend',
             match=dict(event='route_gate', level=12, label='todano-battery-held-through-bend')),
        dict(label='the Tractor Beam seats the battery in the charger',
             match=dict(event='route_gate', level=12, label='todano-battery-charged')),
        dict(label='the charger opens the bulkhead',
             match=dict(event='route_gate', level=12, label='todano-battery-opens-bulkhead')),
        dict(label='Ratchet crosses the bulkhead and reaches the second Inspector Bot',
             match=dict(event='route_gate', level=12, label='todano-reached-second-inspector')),
    ],
    'boldan-magnetic-wall': [
        dict(label='Ratchet triggers the walkway rotation',
             match=dict(event='actor', level=13, index=571, moby_class='0x0d65', state=2)),
        dict(label='walkway finishes rotating',
             match=dict(event='actor', level=13, index=571, moby_class='0x0d65', state=7)),
        dict(label='Ratchet traverses the upright section', match=dict(event='waypoint', level=13, index=0)),
    ],
    'boldan-entrance-switch': [
        dict(label='Ratchet presses the floor switch behind the main entrance',
             match=dict(event='route_gate', level=13, label='boldan-entrance-switch-pressed')),
        dict(label='the forcefield clears and Ratchet completes the entrance objective',
             match=dict(event='objective', level=13, row=1, done=True, initial=False)),
        dict(label='Ratchet crosses the open main entrance',
             match=dict(event='route_gate', level=13, label='boldan-main-entrance-crossed')),
    ],
    'boldan-silver-city': [
        dict(label='Ratchet rides the lift to the city ladder',
             match=dict(event='route_gate', level=13, label='boldan-city-lift-top')),
        dict(label='climbing the ladder completes Explore Silver City',
             match=dict(event='objective', level=13, row=2, done=True, initial=False)),
        dict(label='Ratchet reaches the walkable landing in Silver City',
             match=dict(event='route_gate', level=13, label='boldan-silver-city-walkable')),
    ],
    'boldan-blocked-line-release': [
        dict(label='Ratchet grinds along the centre power line',
             match=dict(event='view', level=13, state=0x27), minimum=dict(tick=1625)),
        dict(label='Ratchet grabs the line beneath its support after a hit',
             match=dict(event='view', level=13, state=0x71)),
        dict(label='Ratchet releases the obstructed line and falls',
             match=dict(event='view', level=13, state=6)),
    ],
    'boldan-power-lines': [
        dict(label='Ratchet grinds the final group of power lines',
             match=dict(event='view', level=13, state=0x27), minimum=dict(tick=5120)),
        dict(label='Ride the power lines completes after the crossing',
             match=dict(event='objective', level=13, row=3, done=True, initial=False)),
        dict(label='Ratchet reaches solid ground beyond the power lines',
             match=dict(event='route_gate', level=13, label='boldan-power-line-landing')),
    ],
    'boldan-wall-camera': [
        dict(label='walkway finishes rotating',
             match=dict(event='actor', level=13, index=571, moby_class='0x0d65', state=7)),
        dict(label='camera is in front of the magnetic wall after rotation',
             match=dict(event='view', level=13, mode=0, magnetic=True),
             minimum=dict(tick=160, eye_height=1.0)),
    ],
    'aranos-prison-camera': [
        dict(label='Clank recovers from the lava fall', match=dict(event='recover', level=14)),
        dict(label='first recovered view is close to the restored Clank body',
             match=dict(event='view', level=14, mode=0, state=0x3f, hp=4),
             maximum=dict(eye_distance=4.0, ticks_since_recovery=8)),
    ],
    'aranos-prison-power': [
        dict(label='Clank leads the four Microbots through the port',
             match=dict(event='route_gate', level=14, label='aranos-four-bot-port-open')),
        dict(label='the cell power switch completes Free Ratchet from Prison Cell',
             match=dict(event='objective', level=14, row=0, played_level=14, done=True, initial=False)),
        dict(label='the power switch disables the central guard',
             match=dict(event='route_gate', level=14, label='aranos-central-guard-disabled')),
    ],
    'aranos-hangar-reunion': [
        dict(label='The hangar reunion completes the native objective',
             match=dict(event='objective', level=14, row=1, played_level=14, done=True, initial=False)),
        dict(label='Ratchet regains control after the reunion',
             match=dict(event='route_gate', level=14, label='aranos-reunion-control')),
    ],
    'aranos-upper-forcefield-pad': [
        dict(label='The upper pad completes the forcefield objective',
             match=dict(event='objective', level=14, row=2, played_level=14, done=True, initial=False)),
        dict(label='The forcefield is disabled',
             match=dict(event='route_gate', level=14, label='aranos-forcefield-disabled')),
    ],
    'aranos-qwark-purchase': [
        dict(label='Finding the seller completes the base exploration objective',
             match=dict(event='objective', level=14, row=3, played_level=14, done=True, initial=False)),
        dict(label='The seller charges 20,000 bolts',
             match=dict(event='progress', level=14, bolt_delta=-20000)),
        dict(label='The Qwark figure purchase completes the native objective',
             match=dict(event='objective', level=14, row=4, played_level=14, done=True, initial=False)),
        dict(label='Ratchet receives the Qwark figure and regains control',
             match=dict(event='route_gate', level=14, label='aranos-figure-controls-return')),
    ],
    'aranos-clank-lava-crossing': [
        dict(label='Clank climbs from the ledge above the lava',
             match=dict(event='ledge_climb', level=14)),
        dict(label='Clank stands on the east side of the lava room',
             match=dict(event='route_gate', level=14, label='aranos-east-ledge')),
    ],
    'aranos-clank-hammer-bot': [
        dict(label='the Hammer Bot leaves its cage',
             match=dict(event='route_gate', level=14, label='aranos-hammer-bot-awake')),
        dict(label='the Hammer Bot breaks the first barrier',
             match=dict(event='route_gate', level=14, label='aranos-first-arc-broken')),
        dict(label='Clank walks through the cleared doorway',
             match=dict(event='route_gate', level=14, label='aranos-past-first-arcs')),
    ],
    'snivelak-turret-engagement': [
        dict(label='the arena introduction plays', match=dict(event='route_gate', level=16, label='snivelak-boss-film-starts')),
        dict(label='Ratchet reaches the rooftop turret', match=dict(event='route_gate', level=16, label='snivelak-roof-turret')),
        dict(label='the mech reaches its waypoint and switches to the attack',
             match=dict(event='route_gate', level=16, label='snivelak-mech-attacks-turret')),
        dict(label='the mech fires a missile toward the rooftop',
             match=dict(event='actor', level=16, moby_class='0x0f4e', state=0)),
        # The turret mounts with 592 HP remaining. Its health pvar is a positive f32 stored as bits.
        dict(label='turret fire reduces the mech’s health',
             match=dict(event='actor', level=16, moby_class='0x0f79', index=328),
             minimum=dict(tick=2700), maximum=dict(pvar_20=0x4413e000)),
        dict(label='the mech enters its next phase after turret damage',
             match=dict(event='actor', level=16, moby_class='0x0f79', index=328, state=9),
             minimum=dict(tick=2700), maximum=dict(pvar_20=0x44070000)),
        dict(label='the mech destroys the first rooftop turret',
             match=dict(event='route_gate', level=16, label='snivelak-first-turret-destroyed')),
    ],
    'smolg-damosel-coordinates': [
        dict(label='Ratchet starts with the exact purchase price',
             match=dict(event='progress', level=17, bolts=40000)),
        dict(label='the dockside seller introduces the coordinates',
             match=dict(event='route_gate', level=17, label='smolg-seller-introduction')),
        dict(label='the Damosel unlock completes the docked ships objective',
             match=dict(event='objective', level=17, row=2, done=True, initial=False)),
        dict(label='the seller charges the full 40,000 bolts',
             match=dict(event='progress', level=17, bolt_delta=-40000)),
        dict(label='the native coordinates sale scene plays',
             match=dict(event='route_gate', level=17, label='smolg-coordinates-sale-started')),
        dict(label='field controls return on Smolg',
             match=dict(event='route_gate', level=17, label='smolg-resume-after-purchase')),
    ],
    'snivelak-rescue-angela': [
        dict(label='Ratchet reaches the first rooftop turret',
             match=dict(event='route_gate', level=16, label='snivelak-roof-turret')),
        dict(label='Ratchet reaches the final turret after the earlier turrets break',
             match=dict(event='route_gate', level=16, label='snivelak-middle-turret-ready')),
        dict(label='the rescue completes the native mission',
             match=dict(event='objective', level=16, row=0, played_level=16, done=True, initial=False)),
        dict(label='the rescue unlocks Smolg',
             match=dict(event='route_gate', level=16, label='snivelak-rescue-smolg-unlocked')),
        dict(label='Ratchet regains control on the rooftop',
             match=dict(event='route_gate', level=16, label='snivelak-control-after-angela')),
    ],
    'smolg-distribution-part': [
        dict(label='the Hypnomatic part completes the Distribution Facility objective',
             match=dict(event='objective', level=17, row=0, done=True, initial=False)),
        dict(label='the native pickup scene plays',
             match=dict(event='route_gate', level=17, label='smolg-part-scene')),
        dict(label='Ratchet can leave the pickup site',
             match=dict(event='route_gate', level=17, label='smolg-left-pickup-site')),
    ],
    'smolg-warehouse-lift': [
        dict(label='entering the warehouse reveals its objective',
             match=dict(event='route_gate', level=17, label='smolg-warehouse-discovered')),
        dict(label='the Electrolyzer puzzle enables the lift',
             match=dict(event='route_gate', level=17, label='smolg-warehouse-panel')),
        dict(label='Triangle sends Ratchet up on the lift',
             match=dict(event='route_gate', level=17, label='smolg-lift-moving')),
        dict(label='Ratchet reaches the upper landing',
             match=dict(event='route_gate', level=17, label='smolg-lift-upper')),
        dict(label='the Grelbin unlock completes the Warehouse objective',
             match=dict(event='objective', level=17, row=1, done=True, initial=False)),
        dict(label='the warehouse cinematic has played and Ratchet can continue',
             match=dict(event='route_gate', level=17, label='smolg-warehouse-exit')),
    ],
    'damosel-save-overrun-planet': [
        dict(label='meeting the Hypnotist completes the native Damosel objective',
             match=dict(event='objective', level=18, row=0, done=True, initial=False)),
        dict(label='Ratchet regains control in the plaza after meeting the Hypnotist',
             match=dict(event='route_gate', level=18, label='damosel-hypnotist-scene-ends')),
    ],
    'damosel-hypnomatic-purchase': [
        dict(label='The Hypnomatic purchase completes the native objective',
             match=dict(event='objective', level=18, row=1, played_level=18, done=True, initial=False)),
        dict(label='The Hypnotist charges 10,000 bolts',
             match=dict(event='progress', level=18, bolt_delta=-10000)),
        dict(label='Ratchet receives the Hypnomatic and regains control',
             match=dict(event='route_gate', level=18, label='damosel-hypnomatic-controls-return')),
    ],
    'damosel-ultra-mech-pad': [
        dict(label='the native transformation plays on Damosel',
             match=dict(event='route_gate', level=18, label='damosel-launch-scene')),
        dict(label='Giant Clank is controllable on the moon',
             match=dict(event='route_gate', level=23, label='damosel-moon-arrival')),
        dict(label='The mothership fight gives Giant Clank health and ammunition',
             match=dict(event='giant_loadout', level=23), minimum=dict(hp=1, gun_ammo=1, special_ammo=1)),
    ],
    'damosel-freight-rail-grind': [
        dict(label='Ratchet keeps grinding along the Damosel freight rail',
             match=dict(event='view', level=18, state=39), minimum=dict(tick=160)),
    ],
    'damosel-freight-rail-transfers': [
        dict(label='Ratchet transfers to the left freight rail',
             match=dict(event='route_gate', level=18, label='first-rail-transferred')),
        dict(label='Ratchet transfers back to the right freight rail',
             match=dict(event='route_gate', level=18, label='second-rail-transferred')),
    ],
    'damosel-freight-roof-jump': [
        dict(label='Ratchet reaches the last train crossing',
             match=dict(event='route_gate', level=18, label='damosel-twelfth-transfer')),
        dict(label='The rail hop carries Ratchet onto the roof before the second press',
             match=dict(event='view', level=18, state=0x29), minimum=dict(tick=4055), maximum=dict(tick=4106)),
        dict(label='Ratchet jumps from the moving train roof after pressing Cross again',
             match=dict(event='view', level=18, state=7), minimum=dict(tick=4110), maximum=dict(tick=4190)),
    ],
    'damosel-freight-curved-rail': [
        dict(label='Ratchet transfers from the moving roof to the curved rail',
             match=dict(event='route_gate', level=18, label='damosel-curve-landing')),
        dict(label='Ratchet stays on the curved rail to its exit',
             match=dict(event='route_gate', level=18, label='damosel-curve-exit')),
    ],
    'damosel-freight-airborne-transfer': [
        dict(label='Ratchet starts the final train crossing on the outer rail',
             match=dict(event='route_gate', level=18, label='damosel-outer-train-track')),
        dict(label='Ratchet jumps onto the middle rail over open air',
             match=dict(event='route_gate', level=18, label='damosel-middle-train-track')),
    ],
    'damosel-freight-through-part': [
        dict(label='Ratchet crosses the gaps in the upper rail',
             match=dict(event='route_gate', level=18, label='damosel-third-rail-gap-crossed')),
        dict(label='Ratchet jumps directly from the helix to the first train',
             match=dict(event='route_gate', level=18, label='damosel-direct-first-car')),
        dict(label='Ratchet reaches the far train while it is still moving toward the deck',
             match=dict(event='route_gate', level=18, label='damosel-final-train-before-warp')),
        dict(label='Ratchet lands on the reward deck',
             match=dict(event='route_gate', level=18, label='damosel-prize-landing')),
        dict(label='Ratchet earns the train-rail Hypnomatic part',
             match=dict(event='objective', level=18, row=2, played_level=18, done=True, initial=False)),
        dict(label='Ratchet uses the reward teleporter to return to the ship',
             match=dict(event='route_gate', level=18, label='damosel-freight-returned-to-ship')),
    ],
    'damosel-freight-line-release': [
        dict(label='Ratchet catches the freight line',
             match=dict(event='view', level=18, state=0x71)),
        dict(label='Ratchet falls after releasing the line',
             match=dict(event='view', level=18, state=6)),
    ],
    'damosel-freight-orb-checkpoint': [
        dict(label='Ratchet earns the train-rail Hypnomatic part',
             match=dict(event='objective', level=18, row=2, played_level=18, done=True, initial=False)),
    ],
    'grelbin-ice-field-mystic': [
        dict(label='Ratchet reaches the ice field from the ship',
             match=dict(event='route_gate', level=19, label='grelbin-ice-field-reached')),
        dict(label='meeting the Mystic completes the native ice field objective',
             match=dict(event='objective', level=19, row=1, done=True, initial=False)),
        dict(label='Ratchet regains control by the Mystic',
             match=dict(event='route_gate', level=19, label='grelbin-mystic-road-open')),
    ],
    'grelbin-native-moonstone': [
        dict(label='the formation shatters from wrench hits',
             match=dict(event='route_gate', level=19, label='grelbin-ice-shattered')),
        dict(label='the picked-up Moonstone retires the formation',
             match=dict(event='route_gate', level=19, label='grelbin-moonstone-collected')),
        dict(label='the pickup credits one Moonstone',
             match=dict(event='route_gate', level=19, label='grelbin-moonstone-credited')),
    ],
    'grelbin-first-moonstone-trade': [
        dict(label='the Mystic accepts nine Moonstones earned in the ice field',
             match=dict(event='objective', level=19, row=2, done=True, initial=False)),
        dict(label='the Mystic debits the Moonstones and opens the next deal',
             match=dict(event='route_gate', level=19, label='grelbin-second-deal-offered')),
    ],
    'grelbin-find-angela': [
        dict(label='meeting Angela completes the native Grelbin objective',
             match=dict(event='objective', level=19, row=0, done=True, initial=False)),
        dict(label='the interlude movie plays after meeting Angela',
             match=dict(event='route_gate', level=19, label='grelbin-angela-film')),
        dict(label='the meeting and film lead to Angela giving Yeedil’s coordinates',
             match=dict(event='route_gate', level=19, label='grelbin-angela-coordinates')),
        dict(label='Ratchet regains control outside Angela’s house',
             match=dict(event='route_gate', level=19, label='grelbin-angela-control-returned')),
    ],
    'grelbin-cave-stairs': [
        dict(label='lower cave collision section', match=dict(event='progress', level=19, variant=1)),
        dict(label='cave double jump', match=dict(event='view', level=19, mode=0, variant=1, state=14)),
        dict(label='cave landing', match=dict(event='view', level=19, mode=0, variant=1, state=2)),
        dict(label='lit cave stairs', match=dict(event='waypoint', level=19, index=0)),
    ],
    'grelbin-glider-to-cave-checkpoint': [
        dict(label='the glider enters the cave through the red mouth',
             match=dict(event='route_gate', level=19, label='grelbin-through-red-mouth')),
        dict(label='the glider begins its authored landing',
             match=dict(event='route_gate', level=19, label='grelbin-native-glider-landing-started')),
        dict(label='Ratchet dismounts and walks to the lower cave checkpoint',
             match=dict(event='route_gate', level=19, label='grelbin-cave-checkpoint-safe')),
    ],
    'grelbin-lower-teleporter': [
        dict(label='south teleporter reaches the lower cave', match=dict(event='progress', level=19, variant=1)),
        dict(label='Ratchet stands after teleporting', match=dict(event='view', level=19, mode=0, variant=1, state=0)),
        dict(label='Ratchet double-jumps in the lower cave', match=dict(event='view', level=19, mode=0, variant=1, state=14)),
        dict(label='Ratchet lands in the lower cave', match=dict(event='view', level=19, mode=0, variant=1, state=0)),
    ],
    'grelbin-ice-field-bridge-control': [
        dict(label='Ratchet solves the bridge Hacker panel through controller input',
             match=dict(event='route_gate', level=19, label='grelbin-bridge-hacker-solved')),
        *(dict(label=f'The {side} ice-field riser reaches its upper position',
               match=dict(event='route_gate', level=19, label=f'grelbin-{side}-riser-raised'))
          for side in ('west', 'northwest', 'north', 'east')),
    ],
    'jamming-array-east-return': [
        dict(label='Ratchet jumps from the east tower and lands on the Array core',
             match=dict(event='route_gate', level=26, label='array-east-core-returned')),
    ],
    'museum-exhibit-camera': [
        dict(label='the follow camera pulls in ahead of the exhibit',
             match=dict(event='view', level=21, mode=0, state=0),
             minimum=dict(tick=144), maximum=dict(eye_distance=3.4)),
    ],
    'museum-exhibit-camera-near': [
        dict(label='camera clears the exhibit from inside its bounds',
             match=dict(event='view', level=21, mode=0, state=0),
             minimum=dict(tick=144), maximum=dict(eye_distance=2.0)),
    ],
    'museum-exhibit-camera-side': [
        dict(label='camera clears the side of the exhibit',
             match=dict(event='view', level=21, mode=0, state=0),
             minimum=dict(tick=144), maximum=dict(eye_distance=3.8)),
    ],
}

MILESTONES['damosel-mothership-through-mapper'] = [
    *MILESTONES['damosel-ultra-mech-pad'],
    dict(label='Giant Clank destroys the core',
         match=dict(event='route_gate', level=23, label='damosel-core-destroyed')),
    dict(label='Giant Clank reaches the bank for the final reload',
         match=dict(event='route_gate', level=23, label='damosel-resupply-bank')),
    dict(label='Giant Clank replenishes the gun before returning to the hull',
         match=dict(event='giant_loadout', level=23), minimum=dict(gun_ammo=90)),
    dict(label='Giant Clank wins the space battle',
         match=dict(event='objective', level=18, row=4, played_level=18, done=True, initial=False)),
    dict(label='Returning from the moon completes the Mapper objective',
         match=dict(event='objective', level=18, row=3, played_level=18, done=True, initial=False)),
    dict(label='Ratchet receives the Mapper',
         match=dict(event='item', level=18, item=5)),
    dict(label='Ratchet regains field control after the Mapper award',
         match=dict(event='route_gate', level=18, label='damosel-mapper-field')),
]

FELTZIN_TRAVEL_MILESTONES = [
    *MILESTONES['feltzin-cruiser-assault'],
    dict(label='Feltzin awards the cruiser assault reward',
         match=dict(event='route_gate', level=5, label='feltzin-assault-reward')),
    dict(label='The mission results open the galaxy map',
         match=dict(event='route_gate', level=5, label='feltzin-destination-map')),
    dict(label='Flight to Notak returns control to Ratchet',
         match=dict(event='route_gate', level=6, label='feltzin-to-notak')),
]

MILESTONES['feltzin-through-notak-wharf'] = FELTZIN_TRAVEL_MILESTONES + [
    dict(label='Ratchet equips the Thermanator from the gadget menu',
         match=dict(event='route_gate', level=6, label='notak-thermanator-equipped-natively')),
    dict(label='The wharf mission completes after the factory route',
         match=dict(event='objective', level=6, row=2, played_level=6, done=True, initial=False)),
    dict(label='The wharf returns control after the closing scene',
         match=dict(event='route_gate', level=6, label='notak-wharf-field-controls')),
]

MILESTONES['jamming-array-full-mission'] = [
    dict(label='The first three transponders go down',
         match=dict(event='route_gate', level=26, label='third-transponder-destroyed')),
    dict(label='The western launch crosses the moving platforms',
         match=dict(event='route_gate', level=26, label='array-last-west-pad')),
    dict(label='The western transponder retires',
         match=dict(event='route_gate', level=26, label='west-transponder-retired')),
    dict(label='The north tower launch lands',
         match=dict(event='route_gate', level=26, label='array-north-tower-landed')),
    dict(label='The northern transponder retires',
         match=dict(event='route_gate', level=26, label='north-transponder-retired')),
    dict(label='Steering after takeoff reaches the east tower',
         match=dict(event='route_gate', level=26, label='array-east-first-stairs')),
    dict(label='All six transponders complete the native mission',
         match=dict(event='objective', level=2, row=1, played_level=26, done=True, initial=False)),
    dict(label='The shuttle returns to the resort and unlocks Barlow',
         match=dict(event='route_gate', level=2, label='jamming-array-barlow-unlocked')),
    dict(label='Ratchet walks away from the resort arrival after the victory',
         match=dict(event='route_gate', level=2, label='jamming-array-resort-walk')),
]

MILESTONES['barlow-wheel-after-short-stop'] = MILESTONES['barlow-machinery-swing-transfer']

MILESTONES['barlow-final-hook-thermanator'] = [
    dict(label='Ratchet holds the glide through the last Swingshot landing',
         match=dict(event='route_gate', level=4, label='barlow-final-gap-landed')),
] + MILESTONES['barlow-ruined-machinery'] + MILESTONES['barlow-thermanator-purchase'] + [
    dict(label='field controls return after the purchase',
         match=dict(event='route_gate', level=4, label='barlow-sale-control-returned')),
]

MILESTONES['barlow-return-pools'] = MILESTONES['barlow-final-hook-thermanator'] + [
    dict(label=label, match=dict(event='route_gate', level=4, label=gate))
    for label, gate in [
        ('Ratchet thaws the frozen pool', 'barlow-first-pool-thawed'),
        ('Ratchet swims into the next room', 'barlow-return-pool-submerged'),
        ('Ratchet freezes the return pool', 'barlow-second-pool-frozen'),
        ('Ratchet climbs from the ice to the upper floor', 'barlow-return-upper-floor'),
    ]
]

MILESTONES['barlow-gadgetron-return'] = [
    dict(label='Gadgetron grants the Bomb Glove',
         match=dict(event='item', level=4, item=12)),
    dict(label='Gadgetron charges 1,000 bolts',
         match=dict(event='progress', level=4, bolt_delta=-1000)),
    dict(label='Quick Select restores the Bomb Glove to the hand',
         match=dict(event='route_gate', level=4, label='glove-reselected')),
    dict(label='Firing spends a bomb',
         match=dict(event='route_gate', level=4, label='bomb-spent')),
    dict(label='The thrown bomb detonates',
         match=dict(event='route_gate', level=4, label='bomb-detonated')),
    dict(label='The return flight reaches Maktar gameplay',
         match=dict(event='route_gate', level=2, label='maktar-landed')),
    dict(label='Ratchet can move with the Bomb Glove after landing',
         match=dict(event='route_gate', level=2, label='glove-held-after-landing')),
]

MILESTONES['barlow-factory-through-feltzin'] = MILESTONES['barlow-return-pools'] + [
    dict(label='Ratchet boards the factory lift',
         match=dict(event='route_gate', level=4, label='barlow-factory-exit-lift-aboard')),
    dict(label='The ship opens the galaxy map',
         match=dict(event='route_gate', level=4, label='barlow-ship-map-open')),
    dict(label='The ship flies to Feltzin',
         match=dict(event='route_gate', level=5, label='barlow-to-feltzin')),
] + FELTZIN_TRAVEL_MILESTONES

MILESTONES['jamming-array-west-to-fourth'] = [
    *MILESTONES['jamming-array-west-pads'],
    dict(label='Ratchet lands on the last western pad',
         match=dict(event='route_gate', level=26, label='array-last-west-pad')),
    *MILESTONES['jamming-array-fourth-transponder'],
]
MILESTONES['jamming-array-west-entry'] = [
    dict(label='Ratchet crosses from the inner pad onto the western arm',
         match=dict(event='route_gate', level=26, label='array-west-platform-entry')),
    *MILESTONES['jamming-array-west-pads'],
]
MILESTONES['grelbin-upper-moonstone-trade'] = [
    *MILESTONES['grelbin-ice-field-bridge-control'],
    *MILESTONES['grelbin-first-moonstone-trade'],
    dict(label='Ratchet earns all sixteen Moonstones for the second trade',
         match=dict(event='route_gate', level=19, label='grelbin-sixteen-stones-earned')),
    dict(label='the Mystic awards the Hypnomatic part and completes the objective',
         match=dict(event='objective', level=19, row=3, played_level=19, done=True, initial=False)),
    dict(label='the trade debits all sixteen Moonstones',
         match=dict(event='route_gate', level=19, label='grelbin-sixteen-stone-debit-complete')),
]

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
LOG_FAILURE = re.compile(r'panicked at|Validation Error|GL_INVALID_|[Dd]evice (?:[Ll]ost|is lost)|out of memory'
                         r'|memory allocation of \d+ bytes failed|Failed to map screenshot'
                         r'|chunk switch: .* (?:has no chunk|not read)')
ACTOR_TRACE = re.compile(
    r'^moby trace tick (?P<tick>\d+): #(?P<index>\d+) class (?P<moby_class>0x[0-9a-f]+) '
    r'state (?P<state>\d+) sub \d+ .*? drawn (?P<drawn>\d+)(?P<tail>.*)$')
ACTOR_ANIMATION = re.compile(r' seq (?P<seq>\d+)/(?P<target_seq>\d+) f (?P<frame>\d+)/\d+\b')
PVAR_TRACE = re.compile(r' \+0x([0-9a-f]+)=(-?\d+)(?=\s|$)')


def cases(selection, branches, gameplay_only=False, checkpoints_from=None, stationary_entry=False):
    levels = set()
    for token in selection.split(','):
        first, dash, last = token.partition('-')
        low, high = int(first), int(last) if dash else int(first)
        if not (low in LEVELS and high in LEVELS and low <= high):
            raise ValueError(f'Invalid level range {token}')
        levels.update(range(low, high + 1))
    if checkpoints_from is not None:
        for level in sorted(levels):
            source = checkpoints_from / f'level-{level:02d}' / 'result.json'
            if not source.is_file():
                continue
            result = json.loads(source.read_text())
            if 'checkpoints' not in result:
                raise ValueError(f'{source} predates checkpoint coverage. Run a new entry survey.')
            for point in result['checkpoints']:
                if point['level'] != level or point['reached_tick'] is not None:
                    continue
                position = ','.join(str(value) for value in [*point['pos'], point['yaw']])
                extra = {'RC_HERO_AT': position, 'RC_SCENES': '0'}
                index = point['index']
                # The v2.00 disc places these Tabora checkpoints in the desert.
                # The first wrench upgrade lets the mission controller keep that chunk.
                if level == 8 and index in {157, 158, 159}:
                    extra['RC_ITEM_ROWS'] = '10:56'
                yield f'level-{level:02d}-checkpoint-{index}', level, extra, {level}
        return
    for level in sorted(levels):
        if stationary_entry:
            yield f'level-{level:02d}-stationary-entry', level, {
                'RC_SCENES': '0', 'RC_PLAY_SCRIPT': '0:stick 0 0', 'RC_QA_TICKS': str(STATIONARY_ENTRY_TICKS),
                'RC_QA_CAPTURE_FROM': '1', 'RC_QA_CAPTURE_EVERY': '4',
            }, {level}
        else:
            yield f'level-{level:02d}', level, {'RC_SCENES': '0'} if gameplay_only else {}, {level}
    if branches:
        for name, (level, extra, required) in BRANCHES.items():
            if level in levels:
                yield name, level, extra, required


def plan_cases(args):
    stationary_entry = getattr(args, 'stationary_entry', False)
    if journey := getattr(args, 'journey', None):
        if args.case or args.branches or args.gameplay_only or args.checkpoints_from:
            raise SystemExit('A journey supplies one continuous controller route with the authored scenes enabled.')
        level = 0
        if args.levels != '0-26':
            level = int(args.levels) if args.levels.isdecimal() else -1
        if level not in LEVELS or not re.fullmatch(r'[a-z0-9-]+', journey.stem):
            raise SystemExit('Set one starting level and use a journey filename with lowercase letters, digits and hyphens.')
        route = read_route(journey)
        destinations = re.findall(
            r'(?:^|;)\s*(?:(?:wait|engage|travel|electrolyze|hack)\s+\S+\s+\d+|fight\s+\S+\s+\d+\s+\S+)'
            r'\s+playable\s+(\d+)\s*(?=;|$)', route,
        )
        required = {level, *map(int, destinations)}
        if not route or required - set(LEVELS):
            raise SystemExit(f'Invalid journey path {journey}')
        extra = {'RC_QA_ROUTE': route, 'RC_QA_OBJECTIVES': '1', 'RC_QA_JOURNEY': '1'}
        if feed := getattr(args, 'journey_feed', None):
            extra['RC_QA_ROUTE_FEED'] = str(feed)
            if args.journey_retry:
                extra['RC_QA_ROUTE_RETRY'] = '1'
        if args.carried_items:
            if level == 0:
                raise SystemExit('The opening-level journey starts with the original loadout.')
            if not re.fullmatch(r'[0-9]+(?:,[0-9]+)*', args.carried_items):
                raise SystemExit('List carried item IDs as comma-separated decimal integers.')
            extra['RC_GIVE_ITEMS'] = args.carried_items
        selected = [(journey.stem, level, extra, required)]
    else:
        selected = list(cases(args.levels, args.branches, args.gameplay_only, args.checkpoints_from,
                              stationary_entry))
    if args.case:
        requested = set(args.case)
        unknown = requested - {name for name, *_ in selected}
        if unknown:
            raise SystemExit(f'Cases unavailable with this selection: {", ".join(sorted(unknown))}')
        selected = [case for case in selected if case[0] in requested]
    plan_ticks = DEFAULT_ENTRY_TICKS if args.ticks is None else args.ticks
    if stationary_entry:
        plan_ticks = min(plan_ticks, STATIONARY_ENTRY_TICKS)
    write_identity(args.output / 'suite.json', {'cases': [name for name, *_ in selected], 'ticks': plan_ticks})
    return selected


def read_events(lines):
    level = None
    recovered_at = None
    last_bolts = None
    last_view_variant = None
    for line in lines:
        if line.startswith(EVENT):
            event = json.loads(line[len(EVENT):])
            if event['event'] == 'entry':
                level = event['level']
                recovered_at = None
                last_bolts = None
                last_view_variant = None
            elif event['event'] == 'progress':
                bolts = event['bolts']
                if last_bolts is not None:
                    event['bolt_delta'] = bolts - last_bolts
                last_bolts = bolts
            elif event['event'] == 'recover':
                recovered_at = event['tick']
            elif event['event'] == 'view' and 'eye' in event:
                event['eye_distance'] = math.dist(event['pos'], event['eye'])
                if recovered_at is not None:
                    event['ticks_since_recovery'] = event['tick'] - recovered_at
                variant = event.get('variant')
                if last_view_variant is not None and variant != last_view_variant:
                    event['first_view_in_chunk'] = True
                last_view_variant = variant
            yield event
        elif level is not None and (match := ACTOR_TRACE.match(line)):
            values = match.groupdict()
            tail = values.pop('tail')
            if anim := ACTOR_ANIMATION.search(tail):
                values.update(anim.groupdict())
            pvars = {f'pvar_{offset}': int(value) for offset, value in PVAR_TRACE.findall(tail)}
            moby_class = values.pop('moby_class')
            yield dict(event='actor', level=level, moby_class=moby_class,
                       **{key: int(value) for key, value in values.items()}, **pvars)


def assess_milestones(expected, events):
    pending = iter(events)
    reached = []
    for milestone in expected:
        distinct = milestone.get('distinct')
        minimum = milestone.get('minimum', {})
        maximum = milestone.get('maximum', {})
        position = milestone.get('position')
        first = None
        for event in pending:
            if not all(event.get(key) == value for key, value in milestone['match'].items()):
                continue
            if any(event.get(key, -math.inf) < value for key, value in minimum.items()):
                continue
            if any(event.get(key, math.inf) > value for key, value in maximum.items()):
                continue
            if position and ('pos' not in event or math.dist(event['pos'], position['at']) > position['radius']):
                continue
            if distinct:
                if first is None:
                    first = event
                    continue
                if event.get('index') != first.get('index') or event[distinct] == first[distinct]:
                    continue
            reached.append(dict(label=milestone['label'], tick=event['tick']))
            break
        else:
            break
    return reached, [milestone['label'] for milestone in expected[len(reached):]]


def checkpoint_coverage(events, env):
    activated = [event for event in events if event['event'] == 'checkpoint']
    locations = [event for event in events if event['event'] == 'checkpoint_location']
    # RC_HERO_AT also sets the initial respawn position. It cannot count as a
    # triggered checkpoint when a run deliberately starts there.
    if 'RC_HERO_AT' in env and activated:
        start = [float(value) for value in env['RC_HERO_AT'].split(',')[:3]]
        if activated[0]['pos'] == start:
            activated = activated[1:]
    result = {}
    for location in locations:
        x, y, z = location['pos']
        tick = next((visit['tick'] for visit in activated if visit['level'] == location['level']
                     and math.hypot(x - visit['pos'][0], y - visit['pos'][1]) < 0.01
                     and abs(z - visit['pos'][2]) <= 2.01), None)
        result[location['level'], location['index']] = dict(location, reached_tick=tick)
    return list(result.values())


def inspect_case(folder, returncode, log):
    lines = log.read_text(errors='replace').splitlines()
    events = list(read_events(lines))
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
    scripted = 'RC_PLAY_SCRIPT' in case['env']
    guided = 'RC_QA_ROUTE' in case['env']
    played = {event['level'] for event in progress}
    fault = next((line.strip() for line in lines if LOG_FAILURE.search(line)), None)
    if returncode or not end:
        failures.append('game exited or timed out before it finished the sweep')
    if fault:
        failures.append('engine or GPU fault in game.log')
    if any(level not in entries for level in required):
        failures.append('expected level entry missing')
    if end and any(level not in played for level in required):
        failures.append('playable mode was never reached')
    elif end and end.get('cells', 0) < 4 and not (scripted or guided):
        review.append('limited coverage')
    if end.get('recoveries'):
        review.append('fell or encountered a fatal hazard')
    if end.get('stalls'):
        review.append('movement stalled')
    reached, missing = assess_milestones(case.get('milestones', []), events)
    if missing and (scripted or guided):
        failures.append(f'replay did not reach {missing[0]}')
    elif missing:
        review.append(f'route stopped before {missing[0]}')
    elif guided and end and (not end.get('route_total') or end.get('route_steps') != end['route_total']):
        failures.append('guided route did not reach every step')
    if 'RC_QA_ROUTE_FEED' in case['env'] and not any(e['event'] == 'route_feed_complete' for e in events):
        failures.append('the campaign route feed did not reach its end marker')
    if not filenames:
        failures.append('no captured frames')
    elif set(event['image'] for event in views) - filenames:
        review.append('missing captures')
    result = dict(exit_code=returncode, levels=entries, progress=progress, samples=views, coverage=end,
                  milestones=dict(reached=reached, missing=missing), fault=fault, failures=failures,
                  review=review, capture_count=len(filenames), checkpoints=checkpoint_coverage(events, case['env']))
    if guided:
        result['route_gates'] = [event for event in events if event['event'] == 'route_gate']
        result['route_blocks'] = [event for event in events if event['event'] in ('route_blocked', 'route_miss')]
        result['route_recoveries'] = [event for event in events if event['event'] == 'recover']
        accepted = [event for event in events if event['event'] in ('route_append', 'route_retry')]
        retries = [event for event in accepted if event['event'] == 'route_retry']
        if retries:
            result['route_retries'] = retries
            failures.append('guided route required a live correction')
        split_steps = lambda route: [step.strip() for step in route.split(';') if step.strip()]
        steps = split_steps(case['env']['RC_QA_ROUTE'])
        for event in accepted:
            steps[event['index']:] = split_steps(event['route'])
        last_step = next((event for event in reversed(events) if event['event'] == 'route_step'), None)
        index = end.get('route_steps', last_step['index'] + 1 if last_step else 0)
        if index < len(steps):
            last_retry = retries[-1]['tick'] if retries else -1
            block = next((event for event in reversed(events) if event['event'] in ('route_blocked', 'route_miss')
                          and event['index'] == index and event['tick'] >= last_retry), None)
            last_view = views[-1] if views else {}
            if block:
                last_view = next((view for view in views if any(trigger['event'] == block['event']
                    and trigger['tick'] == block['tick'] for trigger in view.get('triggers', []))), last_view)
            result['pending_route'] = dict(index=index, action=steps[index],
                tick=(block or last_view).get('tick'), level=(block or last_view).get('level'),
                pos=(block or last_view).get('pos'), image=last_view.get('image'))
    if case['env'].get('RC_QA_OBJECTIVES') == '1':
        result['objectives'] = [event for event in events if event['event'] in ('objective_catalog', 'objective')]
        if not any(event['event'] == 'objective_catalog' for event in result['objectives']):
            failures.append('authored objective catalogue missing')
    (folder / 'result.json').write_text(json.dumps(result, indent=2) + '\n')
    return result


def case_environment(level, extra, ticks):
    env = {'RC_LEVEL': str(level), 'RC_SETTINGS_FILE': '0', 'RC_SAVE_DIR': '0'} | extra
    default = DEFAULT_ENTRY_TICKS if ticks is None else ticks
    budget = int(env.get('RC_QA_TICKS', default))
    env['RC_QA_TICKS'] = str(budget if ticks is None else min(ticks, budget))
    return env


def local(args):
    if not args.offscreen and not os.environ.get('WAYLAND_DISPLAY'):
        raise SystemExit('Run local QA inside the checkout’s isolated Wayland display or use --offscreen.')
    args.output.mkdir(parents=True, exist_ok=True)
    data_digest = file_digest(args.data / 'extract-info.json')
    check_checkpoint_source(args.checkpoints_from, data_digest)
    identity = dict(engine=str(args.engine), engine_sha256=file_digest(args.engine),
        data=str(args.data), data_manifest_sha256=data_digest,
        frame_exact=args.frame_exact, ticks_per_frame=args.ticks_per_frame if args.frame_exact else None)
    if args.offscreen:
        identity['offscreen'] = True
    write_identity(args.output / 'local-build.json', identity)
    profile = {f'RC_{k}': '1' for k in PROFILE_ON} | {f'RC_{k}': '0' for k in PROFILE_OFF}
    profile.update(WGPU_BACKEND='gl', MESA_GL_VERSION_OVERRIDE='3.2', MESA_GLES_VERSION_OVERRIDE='3.1',
                   RC_AUDIO='0', RC_GFX_PRESET='original', RC_GFX_HUD='high', RC_THREADS='1',
                   WGPU_GLES_FRAMEBUFFER_REUSE='1', WGPU_GLES_SKIP_EMPTY='1', WGPU_GLES_CPU_STAGING='1',
                   RC_DETERMINISTIC='1' if args.frame_exact else '0', RC_DUMP_TICKS=str(args.ticks_per_frame),
                   RC_WINDOW_SIZE='640x480')
    if args.offscreen:
        profile.update(RC_HEADLESS='1', EGL_PLATFORM='surfaceless')
    libdir = subprocess.check_output(['rustc', '--print', 'target-libdir'], text=True).strip()
    profile['LD_LIBRARY_PATH'] = str(args.engine.parent / 'deps') + ':' + libdir
    env = {k: v for k, v in os.environ.items() if not k.startswith(('RC_', 'RERAC2_', 'WGPU_'))} | profile
    probe = subprocess.run([args.engine, '--version-json'], env=env, text=True, capture_output=True, timeout=30)
    if probe.returncode:
        raise SystemExit(f'QA engine did not start (exit {probe.returncode}). {probe.stderr.strip()}')
    def run_case(case):
        name, level, extra, required = case
        if args.objectives:
            extra = extra | {'RC_QA_OBJECTIVES': '1'}
        folder = begin_case(args.output, name, level, extra, required, args.ticks, 'local')
        if folder is None:
            return
        overrides = case_environment(level, extra, args.ticks)
        log = folder / 'game.log'
        argv = [str(args.engine), '--data-dir', str(args.data)]
        with log.open('w') as out:
            try:
                status = subprocess.run(argv, env=env | overrides | {'RC_QA_FRAMES': str(folder / 'frames')},
                                        stdout=out, stderr=subprocess.STDOUT, timeout=args.timeout).returncode
            except subprocess.TimeoutExpired:
                status = 124
        finish_case(name, folder, status, log)

    cases = plan_cases(args)
    if args.jobs == 1:
        for case in cases:
            run_case(case)
    else:
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            for _ in pool.map(run_case, cases):
                pass


def begin_case(output, name, level, extra, required, ticks, backend):
    folder = output / name
    config = dict(name=name, level=level, expected_levels=sorted(required), env=case_environment(level, extra, ticks),
                  backend=backend, milestones=MILESTONES.get(name, []))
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


def check_checkpoint_source(source, data_digest):
    if source is None:
        return
    identities = [path for name in ('local-build.json', 'device-build.json') if (path := source / name).is_file()]
    if len(identities) != 1 or json.loads(identities[0].read_text())['data_manifest_sha256'] != data_digest:
        raise RuntimeError('Checkpoint coordinates must come from a survey of the same extracted data.')


def finish_case(name, folder, status, log):
    result = inspect_case(folder, status, log)
    print(f'{name}  {result["coverage"].get("cells", 0)} cells  '
          f'{result["capture_count"]} frames  ' +
          ', '.join(result['failures'] + result['review'] or ['ready for visual review']), flush=True)


def report(args):
    from PIL import Image, ImageDraw, ImageOps, ImageStat
    from qa_render import MAX_TICK_GAP, aranos_ladder_view, array_sky_edge_strength, inspect_samples, ladder_rungs

    rows, overview = [], []
    for path in sorted(args.output.glob('*/result.json')):
        case = path.parent
        result = json.loads(path.read_text())
        check_ladder = case.name == 'aranos-opening-ladder'
        check_sky = case.name == 'jamming-array-sky-pan'
        # A delayed device render can straddle the next four-tick capture interval.
        max_tick_gap = 8 if (case / 'device.json').is_file() else MAX_TICK_GAP
        temporal = inspect_samples(result['samples'], case / 'frames', max_tick_gap)
        temporal_images = {lead['image']: lead['patch_tiles'] for lead in temporal['leads']}
        profiles = {}
        tiles = []
        ladder_frames = []
        sky_edges = []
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
                # Mark possible blank output during gameplay with no intentional fade or wipe.
                pink = sum(r > 223 and b > 204 and g < 60 for r, g, b in world.resize((108, 60)).getdata())
                gameplay = event['mode'] == 0 and not event.get('screen_transition', False)
                profiles[event['image']] = dict(mean=mean, spread=spread, magenta_samples=pink,
                    suspect=gameplay and (spread < 3 or pink > 24))
                if check_ladder and gameplay and aranos_ladder_view(event) and ladder_rungs(rgb) >= 3:
                    ladder_frames.append(event['image'])
                if check_sky and gameplay and 224 <= event['level_tick'] <= 256:
                    strength = array_sky_edge_strength(rgb)
                    sky_edges.append(strength)
                    profiles[event['image']]['sky_edge_strength'] = round(strength, 1)
                preview = ImageOps.contain(rgb, (280, 210))
                tiles.append((preview, event, profiles[event['image']]))
        for offset in range(0, len(tiles), 15):
            page = Image.new('RGB', (900, 5 * 248), '#181b22')
            draw = ImageDraw.Draw(page)
            for i, (thumbnail, event, metric) in enumerate(tiles[offset:offset+15]):
                x, y = (i % 3) * 300 + 10, (i // 3) * 248 + 10
                page.paste(thumbnail, (x, y))
                xyz = ', '.join(f'{v:.1f}' for v in event['pos'])
                patch = temporal_images.get(event['image'])
                color = '#ffb98a' if metric['suspect'] or patch else '#e5e9f4'
                draw.text((x, y + 213), f'L{event["level"]:02}  tick {event["tick"]}  ({xyz})', fill=color)
                triggers = ', '.join(f'L{t["level"]:02} {t["event"]} {t["tick"]}'
                                     for t in event.get('triggers', []))
                detail = triggers or (f'world change {patch} tiles' if patch else f'luma {metric["mean"]}   spread {metric["spread"]}')
                draw.text((x, y + 228), f'mode {event["mode"]}   {detail}', fill=color)
            page.save(case / f'views-{offset // 15 + 1:02d}.png')
        if tiles:
            representative = [tile for tile in tiles if tile[1]['mode'] == 0] or tiles
            overview.append((case.name, representative[0], representative[-1]))
        (case / 'image-metrics.json').write_text(json.dumps(profiles, indent=2) + '\n')
        suspects = sum(item['suspect'] for item in profiles.values())
        checkpoints = result.get('checkpoints', [])
        failures = result['failures'].copy()
        if check_ladder and len(ladder_frames) < 2:
            failures.append('fewer than two approach views show the illuminated ladder rungs')
        if check_sky:
            if temporal['status'] != 'checked':
                failures.append('sky pan has no usable stationary comparison')
            if len(sky_edges) < 6:
                failures.append('sky pan is missing the frames that expose polygon edges')
            elif sum(strength > 8.0 for strength in sky_edges) >= 3:
                failures.append('hard polygon edges in the sky during the pan')
        near_budget = [
            gate for gate in result.get('route_gates', [])
            if not gate.get('fixed_delay') and gate.get('budget_ticks', 0) > 0
            and gate['elapsed_ticks'] * 4 >= gate['budget_ticks'] * 3
        ]
        review = result['review'].copy()
        if near_budget:
            review.append(f'{len(near_budget)} gates used at least 75% of their time allowance')
        row = dict(case=case.name, cells=result['coverage'].get('cells', 0), frames=len(tiles),
                   milestones=result.get('milestones'),
                   checkpoints_reached=sum(point['reached_tick'] is not None for point in checkpoints),
                   checkpoints_found=len(checkpoints),
                   suspects=suspects, temporal_render=temporal,
                   failures=failures, review=review)
        if 'route_gates' in result:
            row['route_difficulty'] = dict(near_budget=near_budget, blocks=result.get('route_blocks', []),
                                           recoveries=result.get('route_recoveries', []),
                                           corrections=len(result.get('route_retries', [])))
        if check_ladder:
            row['ladder_frames'] = ladder_frames
        rows.append(row)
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
              f'{row["checkpoints_reached"]}/{row["checkpoints_found"]} checkpoints  '
              + ', '.join(row['failures'] + row['review']))
    if rows:
        checked = sum(row['temporal_render']['status'] == 'checked' for row in rows)
        leads = sum(len(row['temporal_render']['leads']) for row in rows)
        print(f'Temporal render review checked {checked} cases, skipped {len(rows) - checked}, found {leads} leads')
    plan = args.output / 'suite.json'
    pending = sorted(set(json.loads(plan.read_text())['cases']) - {row['case'] for row in rows}) if plan.exists() else []
    if pending:
        print('Pending cases', ', '.join(pending))
    objective_gap = False
    if args.objectives:
        from qa_objectives import report_objectives
        objective_gap = report_objectives(args.output, LEVELS)
    if args.check and (not plan.is_file() or pending or objective_gap or any(row['failures'] for row in rows)):
        raise SystemExit('QA assertions failed or the recorded suite is incomplete.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='task', required=True)
    objectives = sub.add_parser('objectives', help='audit mission receipts without processing screenshots')
    objectives.add_argument('output', type=lambda p: Path(p).resolve())
    objectives.add_argument('suites', nargs='+', type=lambda p: Path(p).resolve(strict=True),
                            help='one or more QA run directories from the same build')
    objectives.add_argument('--check', action='store_true', help='require a single complete campaign')
    for command in ('local', 'handheld', 'report'):
        mode = sub.add_parser(command)
        mode.add_argument('output', type=lambda p: Path(p).resolve())
        if command == 'report':
            mode.add_argument('--check', action='store_true', help='fail if a test failed or planned cases are pending')
            mode.add_argument('--objectives', action='store_true', help='audit the disc mission catalogue and require continuous coverage with --check')
        if command != 'report':
            mode.add_argument('--levels', default='0-26')
            mode.add_argument('--case', action='append', help='repeat a named case from the selected levels or checkpoint areas')
            mode.add_argument('--ticks', type=int, help='set the entry budget and cap the scripted case budgets')
            mode.add_argument('--branches', action='store_true')
            mode.add_argument('--gameplay-only', action='store_true', help='skip story scenes in level-entry cases')
            mode.add_argument('--checkpoints-from', type=lambda p: Path(p).resolve(strict=True),
                              help='survey unvisited checkpoint areas from an existing run')
            mode.add_argument('--timeout', type=int, default=300)
        if command == 'local':
            mode.add_argument('--engine', type=lambda p: Path(p).resolve(strict=True), default=ROOT / 'target/debug/rerac2')
            mode.add_argument('--data', type=lambda p: Path(p).resolve(strict=True), required=True)
            mode.add_argument('--jobs', type=int, default=1, help='number of independent local cases to run concurrently')
            mode.add_argument('--offscreen', action='store_true', help='render and capture the game frame without Wayland presentation')
            mode.add_argument('--frame-exact', action='store_true')
            mode.add_argument('--ticks-per-frame', type=int, choices=(1, 2, 3, 4, 8, 12), default=4,
                              help='simulation ticks per rendered frame in frame-exact mode')
            mode.add_argument('--stationary-entry', action='store_true',
                              help='hold neutral input and densely capture the first gameplay view of each level')
            mode.add_argument('--journey', type=lambda p: Path(p).resolve(strict=True), help='drive one controller route across levels in a single game session')
            mode.add_argument('--journey-feed', type=lambda p: Path(p).resolve(strict=True),
                              help='wait for numbered route continuations in this directory while authoring a journey')
            mode.add_argument('--journey-retry', action='store_true',
                              help='pause after a blocked authoring step and accept a replacement route fragment')
            mode.add_argument('--carried-items', help='supply the carried loadout for an isolated journey that starts after Aranos')
            mode.add_argument('--objectives', action='store_true', help='record authored mission completion evidence in each local case')
        if command == 'handheld':
            mode.add_argument('--image', type=lambda p: Path(p).resolve(strict=True), required=True)
            mode.add_argument('--ssh-command', type=lambda p: Path(p).resolve(strict=True), required=True)
            mode.add_argument('--host', default='muos')
            mode.add_argument('--mtp-root', help='USB MTP URL for SD2, such as mtp:/RG40XX-H/SD2')
            mode.add_argument('--handoff-source', type=lambda p: Path(p).resolve(strict=True), required=True)
            mode.add_argument('--wait-for-device', type=int, default=0, metavar='SECONDS')
    args = parser.parse_args()
    if args.task == 'local':
        if args.jobs < 1:
            parser.error('--jobs must be positive')
        if args.stationary_entry:
            if args.journey or args.branches or args.checkpoints_from:
                parser.error('--stationary-entry surveys only level entries')
            if not args.frame_exact or args.ticks_per_frame > 4:
                parser.error('--stationary-entry requires --frame-exact and at most four ticks per rendered frame')
        if args.carried_items and not args.journey:
            parser.error('--carried-items requires --journey')
        if args.journey_feed and (not args.journey or not args.journey_feed.is_dir()):
            parser.error('--journey-feed requires --journey and an existing continuation directory')
        if args.journey_retry and not args.journey_feed:
            parser.error('--journey-retry requires --journey-feed')
    if args.task == 'handheld':
        from qa_transport import handheld
        handheld(args)
    elif args.task == 'objectives':
        from qa_objectives import report_objectives
        if report_objectives(args.output, LEVELS, args.suites) and args.check:
            raise SystemExit('Campaign objectives are incomplete.')
    else:
        {'local': local, 'report': report}[args.task](args)


if __name__ == '__main__':
    main()
