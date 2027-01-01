"""Ordinary exact source merge metadata folded through the existing intent evaluator.

The trusted policy is independent of source flags. All commands here return
intent only; no merge, rebase, PR or worker is executed.
"""
import argparse
import copy
import json
from pathlib import Path
from best_practices_oracle import equal, PI
from freeze_original_source_merge_intents import freeze
from original_app_internal_checks_oracle import snapshot
from original_source_auto_rebase_oracle import CASES, evaluate, source_inputs, snapshot as rebase_snapshot
from original_source_internal_checks_oracle import app_table, candidate, fixtures


def explicit(base, group, flags):
    return dict(base=base, group=group['name'], members=[dict(**member['dep'], next=member['next'],
        automerge=flag['automerge'], platform_automerge=flag['platform'],
        automerge_type='pr') for member, flag in zip(group['updates'], flags, strict=True)])


def native(binary, original, rebase_profiles):
    app = app_table()
    source = {p['source_observation_sha256']:p for p in freeze()}
    counts = dict(snapshots=0, requested=0, member_opt_out=0, disabled_by_trusted_policy=0,
                  represented_members=0, pending_held=0, stale_groups_held=0, existing_rebase_cases=0)
    for scope in app['scopes']:
        for point in scope['scenarios']:
            groups = point['groups']; flags = source[point['observation_sha256']]['groups']
            equal([g['group']['name'] for g in groups], [g['name'] for g in flags])
            for trusted in (False, True):
                req = snapshot(original, scope, point, groups)
                req['policy']['automerge'] = trusted
                req['group_merge_intents'] = [explicit(req['base'], g['group'], f['flags'])
                                               for g, f in zip(groups, flags, strict=True)]
                prior = evaluate(binary, req)
                actual = copy.deepcopy(req); actual.pop('group_merge_intents'); actual['source_group_merge_intents'] = True
                got = evaluate(binary, actual)
                equal(got, prior)
                by_name = {g['group']['name']:g for g in groups}
                expected_status = ('requested' if trusted else 'disabled_by_trusted_policy') if scope['project'] == PI else 'member_opt_out'
                expected_mode = 'renovo_managed_pr' if scope['project'] == PI else None
                for item in got['decisions']:
                    equal(item['merge_intent'], dict(status=expected_status, mode=expected_mode))
                    if by_name[item['group']]['pending']:
                        equal(item['action'], 'hold_checks'); counts['pending_held'] += 1
                    counts[expected_status] += 1
                counts['snapshots'] += 1
                counts['represented_members'] += sum(len(g['members']) for g in groups)
        mixed, = [p for p in scope['scenarios'] if p['scenario'] == 'mixed_age']
        transitions = [t for t in app['membership_transitions'] if t['project'] == scope['project']]
        stale = snapshot(original, scope, mixed, [dict(group=t['previous']) for t in transitions])
        stale['source_group_merge_intents'] = True; stale['policy']['automerge'] = True
        for item in evaluate(binary, stale)['decisions']:
            equal('merge_intent' in item, False); equal(item['action'], 'hold_checks')
            counts['stale_groups_held'] += 1
        common, = [p for p in scope['scenarios'] if p['scenario'] == 'common_currents']
        project = scope['project']
        case, = [c for c in CASES if c['name'] == ('pi_source_automerge' if project == PI else 'eslint_default_conflicted_mode')]
        req = rebase_snapshot(rebase_profiles[project], case)
        common_group, = common['groups']
        equal(req['desired'], [common_group['group']])
        req['source_internal_checks'] = dict(candidate_request=candidate(original, project, 'common_currents',scope['source_base']),
            expected_observation_sha256=common['observation_sha256'], complete=True, ordinary_unpend_request_absent=True)
        expected = evaluate(binary, req)
        req.pop('group_merge_intents'); req['source_group_merge_intents'] = True
        actual = evaluate(binary, req)
        equal(actual, expected)
        item, = actual['decisions']; equal(item['action'], case['action']); equal(item['source_auto_rebase'], case['expected'])
        counts['existing_rebase_cases'] += 1
    equal(counts['snapshots'], 12); equal(counts['represented_members'],114)
    equal(counts['requested'],13); equal(counts['disabled_by_trusted_policy'],13); equal(counts['member_opt_out'],50)
    equal(counts['stale_groups_held'],3); equal(counts['existing_rebase_cases'],2)
    return counts


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--reference-root',type=Path,required=True);p.add_argument('--binary',type=Path,required=True)
    a=p.parse_args();original,_,_=fixtures(a.reference_root)
    print(json.dumps(dict(native=native(a.binary.resolve(),original,source_inputs(a.reference_root)),
                          external_operations=0),indent=2))


if __name__=='__main__':
    main()
