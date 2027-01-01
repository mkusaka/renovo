"""Compare actual fixed source history metadata in the existing ordinary typed lifecycle."""
import argparse
import copy
import json
from pathlib import Path

from best_practices_oracle import equal, PI
from freeze_original_all_app_closed_history import freeze, SOURCE_SHA
from original_all_app_closed_history_source_oracle import PRIORITY_SHA
from original_app_internal_checks_oracle import snapshot
from original_complete_tree_candidates_native_oracle import fixture
from original_source_auto_rebase_oracle import evaluate
from original_source_internal_checks_oracle import app_table, fixtures


def native(binary, original, history_raw):
    source = json.loads(history_raw); table = freeze(history_raw)
    priority = fixture('branch-priority.reference.json', PRIORITY_SHA)
    app = app_table()
    counts = dict(snapshots=0, source_recreation_allowed=0, no_matching=0, matching_closed=0,
                  create=0, pending_hold=0, quota_hold=0, stale_groups_held=0)
    for scope in app['scopes']:
        project = scope['project']
        for point, case, order in zip(scope['scenarios'], source['projects'][project]['cases'], priority['projects'][project]['cases'], strict=True):
            equal(point['observation_sha256'], case['observation_sha256']); equal(case['scenario'], order['scenario'])
            entries = [e for e in table['entries'] if e['source_observation_sha256'] == point['observation_sha256']]
            by_name = {e['group']['name']:e for e in entries}
            groups = {g['group']['name']:g for g in point['groups']}
            equal(sorted(by_name), sorted(groups))
            req = snapshot(original, scope, point, point['groups']); req.pop('pr_creation_order')
            prior = evaluate(binary, req)
            base = req['base']; target_branch = entries[0]['target_branch']
            equal([e['target_branch'] for e in entries], [target_branch]*len(entries))
            closed = [dict(number=10+i, branch=e['branch'], pr_title=e['pr_title'], target_branch=e['target_branch'],
                           state='closed', readback='closed', readback_number=10+i) for i,e in enumerate(entries)]
            by_closed = {r['branch']:r['number'] for r in closed}
            for matched in (False, True):
                observe = dict(base=base,target_branch=target_branch,source_observation_sha256=point['observation_sha256'],
                    source_presentation_sha256=case['presentation_sha256'],complete=True,closed=closed if matched else [])
                actual = copy.deepcopy(req); actual['source_closed_history'] = observe
                got = evaluate(binary, actual)
                expected_ready = [name for name in order['represented_ready_order'] if not matched or by_name[name]['recreate_closed']]
                admitted = set(expected_ready[:2] if project == PI else expected_ready)
                for item in got['decisions']:
                    name=item['group'];e=by_name[name];allow=e['recreate_closed'];held=matched and not allow
                    status='source_recreation_allowed' if allow else 'matching_closed_pr' if held else 'no_matching_closed_pr'
                    review = dict(status=status,source_observation_sha256=e['source_observation_sha256'],
                        source_presentation_sha256=e['source_presentation_sha256'],source_branch=e['branch'],target_branch=e['target_branch'],
                        pr_title=e['pr_title'],recreate_closed=allow,matched_closed_number=by_closed[name] if held else None)
                    equal(item.pop('source_closed_history'),review)
                    if held:
                        action='hold_closed'; counts['matching_closed']+=1
                    elif groups[name]['pending']:
                        action='hold_checks'; counts['pending_hold']+=1
                    elif name in admitted:
                        action='create';counts['create']+=1
                    else:
                        action='hold_quota';counts['quota_hold']+=1
                    if allow:counts['source_recreation_allowed']+=1
                    elif not held:counts['no_matching']+=1
                    equal(item['action'],action)
                if not matched:
                    equal(got,prior)
                else:
                    equal(got['dashboard_update'],None)
                counts['snapshots']+=1
            if point['scenario']=='mixed_age':
                transitions=[t for t in app['membership_transitions'] if t['project']==project]
                stale=snapshot(original,scope,point,[dict(group=t['previous']) for t in transitions])
                stale['source_closed_history']=dict(base=base,target_branch=target_branch,source_observation_sha256=point['observation_sha256'],
                    source_presentation_sha256=case['presentation_sha256'],complete=True,closed=[])
                for item in evaluate(binary,stale)['decisions']:
                    equal(item['action'],'hold_incomplete');equal(item['source_closed_history']['status'],'presentation_unavailable')
                    equal(item['source_internal_checks']['status'],'unrepresented');counts['stale_groups_held']+=1
    equal(counts['snapshots'],12);equal(counts['source_recreation_allowed'],18);equal(counts['no_matching'],29);equal(counts['matching_closed'],29);equal(counts['stale_groups_held'],3)
    return counts


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','history-reference','binary'):p.add_argument('--'+name,type=Path,required=True)
    a=p.parse_args();original,_,_=fixtures(a.reference_root)
    print(json.dumps(dict(native=native(a.binary.resolve(),original,a.history_reference.read_bytes()),external_operations=0),indent=2))


if __name__=='__main__':main()
