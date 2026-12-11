"""Audit advancement against the complete mission catalogue observed from the disc."""

import json


def cut_from_release(row):
    # Yeedil's cut orbital battle has neither a show nor a completion predicate
    # on the NTSC-U v2.00 disc. Keep its text row visible in the audit.
    return (row['level'], row['row'], row['text'], row['kind'], row['arg'], row['observable']) == (
        20, 0, 4579, 11, 0, False
    )


def build_identity(suite):
    receipt_types = {'local-build.json': 'engine_sha256', 'device-build.json': 'sha256'}
    receipts = [(suite / name, field) for name, field in receipt_types.items() if (suite / name).is_file()]
    if len(receipts) != 1:
        raise SystemExit(f'Expected one QA build receipt in {suite}.')
    path, field = receipts[0]
    receipt = json.loads(path.read_text())
    return path.name, receipt[field], receipt['data_manifest_sha256']


def report_objectives(output, required_levels, suites=()):
    suites = tuple(dict.fromkeys(suites or (output,)))
    combined = len(suites) > 1
    if combined and len({build_identity(suite) for suite in suites}) != 1:
        raise SystemExit('The suites use different builds, backends or extracted data.')
    catalogue = None
    receipts = {}
    blocked = []
    completed_routes = {}
    playable_levels = {}
    results = (path for suite in suites for path in sorted(suite.glob('*/result.json')))
    for path in results:
        result = json.loads(path.read_text())
        events = result.get('objectives', [])
        if not events:
            continue
        case = json.loads((path.parent / 'case.json').read_text())
        name = str(path.parent) if combined else case['name']
        env = case['env']
        continuous = (
            env.get('RC_LEVEL') == '0' and env.get('RC_SCENES') != '0'
            and env.get('RC_QA_JOURNEY') == '1'
            and not {'RC_HERO_AT', 'RC_GIVE_ITEMS', 'RC_ITEM_ROWS', 'RC_WEAPON_XP', 'RC_CHEATS', 'RC_GRAVITY_AT',
                     'RC_QA_STARTING_BOLTS', 'RC_QA_STARTING_PROGRESS'} & env.keys()
        )
        found = {(e['level'], e['row']): e for e in events if e['event'] == 'objective_catalog'}
        if catalogue is not None and catalogue != found:
            raise SystemExit('The runs have different authored objective catalogues.')
        catalogue = found
        if 'pending_route' in result:
            blocked.append({'case': name, **result['pending_route']})
        passed = not result['failures']
        if continuous:
            playable_levels[name] = {event['level'] for event in result['progress']}
        if continuous and passed:
            completed_routes[name] = set()
        first_retry = min((event['tick'] for event in result.get('route_retries', [])), default=None)
        for event in events:
            if event['event'] != 'objective' or event['initial'] or not event['done']:
                continue
            key = event['level'], event['row']
            had_retry = first_retry is not None and first_retry <= event['tick']
            receipts.setdefault(key, []).append(dict(case=name, tick=event['tick'],
                                                    played_level=event['played_level'], continuous=continuous,
                                                    live_correction=had_retry, case_passed=passed))
            if name in completed_routes:
                completed_routes[name].add(key)
    if not catalogue:
        raise SystemExit('No authored mission catalogue was recorded. Run local QA with --objectives or --journey.')

    rows = []
    playable_objectives = set()
    for key, objective in sorted(catalogue.items()):
        evidence = receipts.get(key, [])
        if cut_from_release(objective):
            status = 'cut from release'
        elif any(receipt['continuous'] and receipt['case_passed'] for receipt in evidence):
            status = 'continuous'
        elif any(receipt['case_passed'] for receipt in evidence):
            status = 'isolated'
        elif any(receipt['continuous'] and receipt['live_correction'] for receipt in evidence):
            status = 'continuous with live corrections'
        elif evidence:
            status = 'observed in incomplete replay'
        else:
            status = 'unreached' if objective['observable'] else 'needs completion witness'
        if status != 'cut from release':
            playable_objectives.add(key)
        rows.append(dict(objective, status=status, evidence=evidence))
    required = set(required_levels)
    complete = [case for case, seen in completed_routes.items()
                if playable_objectives <= seen and required <= playable_levels[case]]
    journeys = {case: {'playable_levels': sorted(played), 'missing_levels': sorted(required - played)}
                for case, played in playable_levels.items()}
    output.mkdir(parents=True, exist_ok=True)
    (output / 'objective-coverage.json').write_text(json.dumps(
        dict(objectives=rows, journeys=journeys, blocked=blocked, complete_campaigns=complete), indent=2) + '\n')
    for status in ('continuous', 'continuous with live corrections', 'isolated', 'observed in incomplete replay', 'unreached',
                   'needs completion witness', 'cut from release'):
        print(f'{sum(row["status"] == status for row in rows)} campaign objectives {status}')
    for step in blocked:
        print(f'{step["case"]} stopped at step {step["index"] + 1} ({step["action"]}) near {step["pos"]}')
    for case, played in playable_levels.items():
        print(f'{case} reached playable mode in {len(played & required)}/{len(required)} campaign locations')
    if not complete:
        print('No single journey verified every playable objective and location.')
    return not complete
