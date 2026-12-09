"""Audit advancement against the complete mission catalogue observed from the disc."""

import json


def report_objectives(output, required_levels):
    catalogue = None
    receipts = {}
    blocked = []
    completed_routes = {}
    playable_levels = {}
    for path in sorted(output.glob('*/result.json')):
        result = json.loads(path.read_text())
        events = result.get('objectives', [])
        if not events:
            continue
        case = json.loads((path.parent / 'case.json').read_text())
        env = case['env']
        continuous = (
            env.get('RC_LEVEL') == '0' and env.get('RC_SCENES') != '0'
            and env.get('RC_QA_JOURNEY') == '1'
            and not {'RC_HERO_AT', 'RC_GIVE_ITEMS', 'RC_ITEM_ROWS', 'RC_WEAPON_XP', 'RC_CHEATS', 'RC_GRAVITY_AT'} & env.keys()
        )
        found = {(e['level'], e['row']): e for e in events if e['event'] == 'objective_catalog'}
        if catalogue is not None and catalogue != found:
            raise SystemExit('The runs have different authored objective catalogues.')
        catalogue = found
        if 'pending_route' in result:
            blocked.append({'case': case['name'], **result['pending_route']})
        if continuous:
            playable_levels[case['name']] = {event['level'] for event in result['progress']}
        if continuous and not result['failures']:
            completed_routes[case['name']] = set()
        for event in events:
            if event['event'] != 'objective' or event['initial'] or not event['done']:
                continue
            key = event['level'], event['row']
            receipts.setdefault(key, []).append(dict(case=case['name'], tick=event['tick'],
                                                    played_level=event['played_level'], continuous=continuous))
            if case['name'] in completed_routes:
                completed_routes[case['name']].add(key)
    if not catalogue:
        raise SystemExit('No authored mission catalogue was recorded. Run local QA with --objectives or --journey.')

    rows = []
    for key, objective in sorted(catalogue.items()):
        evidence = receipts.get(key, [])
        if any(receipt['continuous'] for receipt in evidence):
            status = 'continuous'
        elif evidence:
            status = 'isolated'
        else:
            status = 'unreached' if objective['observable'] else 'needs completion witness'
        rows.append(dict(objective, status=status, evidence=evidence))
    required = set(required_levels)
    complete = [case for case, seen in completed_routes.items()
                if catalogue.keys() <= seen and required <= playable_levels[case]]
    journeys = {case: {'playable_levels': sorted(played), 'missing_levels': sorted(required - played)}
                for case, played in playable_levels.items()}
    (output / 'objective-coverage.json').write_text(json.dumps(
        dict(objectives=rows, journeys=journeys, blocked=blocked, complete_campaigns=complete), indent=2) + '\n')
    for status in ('continuous', 'isolated', 'unreached', 'needs completion witness'):
        print(f'{sum(row["status"] == status for row in rows)} campaign objectives {status}')
    for step in blocked:
        print(f'{step["case"]} stopped at step {step["index"] + 1} ({step["action"]}) near {step["pos"]}')
    for case, played in playable_levels.items():
        print(f'{case} reached playable mode in {len(played & required)}/{len(required)} campaign locations')
    if not complete:
        print('No single journey verified every campaign objective and playable location.')
    return not complete
