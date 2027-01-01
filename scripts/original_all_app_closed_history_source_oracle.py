"""Observe ordinary source history presentation on all six original branch rosters."""
import argparse
import hashlib
import json
from pathlib import Path

from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, require
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_complete_tree_source_oracle import SUPPLIED_SOURCE_SHA, TREE_SHA, capture, read_prior
from original_source_internal_checks_oracle import app_table
from original_source_closed_history_oracle import SOURCE_FILES, source_reference

HISTORY_SHA = '8531bd832678600292d5b36b7e440979406d90b0b50a144294997926dfc0d5ac'
PRIORITY_SHA = '63448f75c7b5b2dbbd6a7fe6f4d573fd024c570682addd1a44c62355cafea8fd'


def canonical(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(',', ':')).encode()


def checked_history(observed):
    app = app_table()
    old = fixture('branch-history.reference.json', HISTORY_SHA)
    priority = fixture('branch-priority.reference.json', PRIORITY_SHA)
    projects = {}
    for project in (ESLINT, PI):
        source = observed['results'][project]
        scope, = [s for s in app['scopes'] if s['project'] == project]
        cases = []
        for case, point, order in zip(source['branch_witness'], scope['scenarios'],
                                      priority['projects'][project]['cases'], strict=True):
            equal(case['scenario'], point['scenario']); equal(order['scenario'], point['scenario'])
            rows = case.pop('source_history')
            for row, branch, title in zip(rows, case['branches'], order['rows'], strict=True):
                equal(row['source_branch'], branch['name']); equal(title['source_branch'], branch['name'])
                equal(row['pr_title'], title['pr_title'])
                require(isinstance(row['base_branch'], str) and row['base_branch'])
                require(isinstance(row['branch_prefix'], str) and row['source_branch'].startswith(row['branch_prefix']))
                require(row['branch_prefix_old'] is None or isinstance(row['branch_prefix_old'], str))
                require(row['recreate_when'] in (None, 'auto', 'always', 'never'))
                require(type(row['recreate_closed']) is bool)
                for actual, member in zip(row['members'], branch['members'], strict=True):
                    equal(actual.pop('identity'), member)
                    require(actual['recreate_when'] in (None, 'auto', 'always', 'never'))
                    require(type(actual['recreate_closed']) is bool)
            if case['scenario'] == 'common_currents':
                equal(rows, old['projects'][project]['branches'])
            names = [r['source_branch'] for r in rows]
            equal(names, point['source_roster_order'])
            groups = {g['group']['name'] for g in point['groups']}
            represented = [r['source_branch'] for r in rows if r['source_branch'] in groups]
            require(len(represented) == len(groups))
            value = dict(scenario=case['scenario'], observation_sha256=point['observation_sha256'],
                         project=project, rows=rows, represented=represented)
            value['presentation_sha256'] = hashlib.sha256(canonical(value)).hexdigest()
            cases.append(value)
        projects[project] = dict(commit=source['commit'], tree=source['tree'], cases=cases)
    equal(observed, fixture('branch-witness.reference.json', SOURCE_SHA))
    equal(sum(len(c['rows']) for p in projects.values() for c in p['cases']), 79)
    equal(sum(len(c['represented']) for p in projects.values() for c in p['cases']), 38)
    return dict(schema=1, revision=REVISION, tree_fixture_sha256=TREE_SHA,
                supplied_source_fixture_sha256=SUPPLIED_SOURCE_SHA, branch_witness_sha256=SOURCE_SHA,
                prior_history_sha256=HISTORY_SHA, prior_priority_sha256=PRIORITY_SHA,
                projects=projects, platform_history_checked=False, remote_stage=False)


def conditional_cases(source):
    cases = []
    for project, scope in source['projects'].items():
        for point in scope['cases']:
            for row in point['rows']:
                if row['source_branch'] not in point['represented']:
                    continue
                for matched in (False, True):
                    number = 17
                    history = [dict(number=number, branch=row['source_branch'], pr_title=row['pr_title'],
                                    target_branch=row['base_branch'], readback='closed')] if matched else []
                    allow = row['recreate_closed']
                    lookups = 0 if allow else 1 if matched or row['branch_prefix'] == row['branch_prefix_old'] else 2
                    cases.append(dict(name=f"{project}:{point['scenario']}:{row['source_branch']}:{matched}",
                        presentation=row, history=history,
                        source_found=number if matched and not allow else None,
                        lookup_calls=lookups, readback_calls=int(matched and not allow)))
    equal(len(cases), 76)
    return cases


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root', 'tree-json', 'public-root', 'supplied-source-json'):
        p.add_argument('--' + name, type=Path, required=True)
    out = p.add_mutually_exclusive_group(required=True)
    out.add_argument('--output', type=Path); out.add_argument('--verify', type=Path)
    a = p.parse_args()
    result = checked_history(capture(a.reference_root, a.tree_json, a.public_root,
                                     read_prior(a.supplied_source_json), collect_history_all=True))
    for filename, digest in SOURCE_FILES.items():
        equal(hashlib.sha256((a.reference_root / filename).read_bytes()).hexdigest(), digest)
    cases = conditional_cases(result)
    result['ordinary_source_conditional_cases'] = source_reference(a.reference_root, cases)
    result['ordinary_source_conditional_cases_sha256'] = hashlib.sha256(canonical(cases)).hexdigest()
    raw = (json.dumps(result, ensure_ascii=False, indent=2, sort_keys=True) + '\n').encode()
    if a.verify:
        require(a.verify.read_bytes() == raw)
    else:
        with a.output.open('xb') as f:
            f.write(raw)
    print(json.dumps(dict(sha256=hashlib.sha256(raw).hexdigest(), source_branches=79,
                          represented_app_groups=38, source_conditional_cases=76, remote_stage=False)))


if __name__ == '__main__':
    main()
