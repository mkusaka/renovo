"""Measure ordinary PR processing order on the six exact original source rosters.

This observes branchify output before and after the pinned sortBranches helper.
No live SCM, issue, package worker, registry, or vulnerability work is run.
"""
import argparse
import hashlib
import json
from pathlib import Path

from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_complete_tree_source_oracle import SUPPLIED_SOURCE_SHA, TREE_SHA, capture, read_prior
from original_source_internal_checks_oracle import app_table

SORT_SOURCE = "lib/workers/repository/process/sort.ts"
SORT_SHA = "979cfd86c9ef1811418eef3632ab71a412a82dc41cd2b8297de1c518284ad733"


def checked_priority(observed):
    projects = {}
    app = app_table()
    for project in (ESLINT, PI):
        source = observed['results'][project]
        scope, = [s for s in app['scopes'] if s['project'] == project]
        cases = []
        for case, point in zip(source['branch_witness'], scope['scenarios'], strict=True):
            equal(case['scenario'], point['scenario'])
            priority = case.pop('source_priority')
            rows = priority['rows']
            names = [b['name'] for b in case['branches']]
            equal([r['source_branch'] for r in rows], names)
            equal(names, point['source_roster_order'])
            equal(len(set(priority['order'])), len(names))
            equal(sorted(priority['order']), sorted(names))
            groups = {g['group']['name']: g for g in point['groups']}
            ordinary = [n for n in priority['order'] if n in groups]
            ready = [n for n in ordinary if not groups[n]['pending']]
            held = [n for n in priority['order'] if n not in groups]
            equal(sorted(held), sorted(b['source_branch'] for b in point['unrepresented']))
            cases.append(dict(scenario=case['scenario'], observation_sha256=point['observation_sha256'],
                              rows=rows, order=priority['order'], represented_order=ordinary,
                              represented_ready_order=ready, unrepresented_order=held))
        projects[project] = dict(commit=source['commit'], tree=source['tree'], cases=cases)
    equal(observed, fixture('branch-witness.reference.json', SOURCE_SHA))
    equal(sum(len(c['order']) for p in projects.values() for c in p['cases']), 79)
    equal(sum(len(c['represented_order']) for p in projects.values() for c in p['cases']), 38)
    equal(sum(len(c['unrepresented_order']) for p in projects.values() for c in p['cases']), 41)
    return dict(schema=1, revision=REVISION, tree_fixture_sha256=TREE_SHA,
                supplied_source_fixture_sha256=SUPPLIED_SOURCE_SHA, branch_witness_sha256=SOURCE_SHA,
                sort_source_sha256=SORT_SHA, projects=projects, whole_repository_quota_verified=False, remote_stage=False)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root', 'tree-json', 'public-root', 'supplied-source-json'):
        p.add_argument('--' + name, type=Path, required=True)
    out = p.add_mutually_exclusive_group(required=True)
    out.add_argument('--output', type=Path); out.add_argument('--verify', type=Path)
    a = p.parse_args()
    equal(hashlib.sha256((a.reference_root / SORT_SOURCE).read_bytes()).hexdigest(), SORT_SHA)
    result = checked_priority(capture(a.reference_root, a.tree_json, a.public_root,
                                      read_prior(a.supplied_source_json), collect_priority=True))
    raw = (json.dumps(result, ensure_ascii=False, indent=2, sort_keys=True) + '\n').encode()
    if a.verify:
        if a.verify.read_bytes() != raw:
            raise ValueError("fixed source priority witness differs")
    else:
        with a.output.open('xb') as f:
            f.write(raw)
    print(json.dumps(dict(sha256=hashlib.sha256(raw).hexdigest(), source_branches=79,
                          represented_app_groups=38, unrepresented=41, remote_stage=False)))


if __name__ == '__main__':
    main()
