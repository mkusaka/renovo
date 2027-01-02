"""Observe printable branch metadata from all six sealed ordinary source rosters.

Only the existing finite in-memory source candidate and pure presentation
helper are used. Final PR body, live metadata and external operations are not
observed. Source observations are independent fixture evidence, not native
renderer inputs or authority. The older common-current result stays exact.
"""
import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path

from best_practices_oracle import equal
from compare import REVISION, require
from original_branch_presentation_oracle import checked_presentation
from original_combined_ordinary_lifecycle_oracle import DATA, DATA_SHA
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_complete_tree_source_oracle import SUPPLIED_SOURCE_SHA, TREE_SHA, capture, read_prior

ROOT = Path(__file__).resolve().parents[1]
COMMON_SHA = "ad43171a9c377d25d9e88bf414a7aeb8f0755201d6eebb1902c48ad2f30206c6"


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def expected(root, tree, public, supplied):
    raw = DATA.read_bytes()
    equal(digest(raw), DATA_SHA)
    cases = json.loads(raw)
    indexes = {(c['project'], c['scenario']): c for c in cases}
    equal(len(indexes), 6)
    observed = capture(root, tree, public, read_prior(supplied), collect_presentation_all=True)
    old = deepcopy(observed)
    for project in old['results'].values():
        for case in project['branch_witness']:
            if case['scenario'] != 'common_currents':
                case.pop('source_presentation')
    old_actual = checked_presentation(old)
    old_raw = (ROOT/'fixtures/original-complete-tree-source/branch-presentation.reference.json').read_bytes()
    equal(digest(old_raw), COMMON_SHA)
    equal(old_actual, json.loads(old_raw))
    previous = fixture('branch-witness.reference.json', SOURCE_SHA)
    scopes = []
    all_branches = all_members = known_branches = known_members = 0
    for project, source in observed['results'].items():
        for case in source['branch_witness']:
            sealed = indexes.pop((project, case['scenario']))
            presentations = case.pop('source_presentation')
            equal([b['name'] for b in case['branches']], sealed['source_roster_order'])
            equal(len(presentations), len(case['branches']))
            known_names = {r['name'] for r in sealed['roster']}
            unsupported = {r['source_branch']: r for r in sealed['unsupported']}
            require(not (known_names & unsupported.keys()))
            rows = []
            for presentation, branch in zip(presentations, case['branches'], strict=True):
                equal(presentation['source_branch'], branch['name'])
                equal([m['identity'] for m in presentation['members']], branch['members'])
                known = branch['name'] in known_names
                if not known:
                    equal(len(presentation['members']), unsupported[branch['name']]['member_count'])
                all_branches += 1
                all_members += len(presentation['members'])
                known_branches += int(known)
                known_members += len(presentation['members']) if known else 0
                rows.append(dict(ordinary_group_represented=known, presentation=presentation))
            scopes.append(dict(project=project, commit=source['commit'], tree=source['tree'],
                               scenario=case['scenario'], observation_sha256=sealed['source_observation_sha256'], rows=rows))
    equal(indexes, {})
    equal(observed, previous)
    equal((all_branches, all_members, known_branches, known_members), (79, 168, 69, 155))
    return dict(schema=1, revision=REVISION, tree_fixture_sha256=TREE_SHA,
                supplied_source_fixture_sha256=SUPPLIED_SOURCE_SHA, branch_witness_sha256=SOURCE_SHA,
                common_presentation_sha256=digest(old_raw), combined_roster_sha256=DATA_SHA,
                synthetic_release_catalog=True, scopes=scopes, ordinary_branches=known_branches,
                ordinary_members=known_members, held_branches=all_branches-known_branches,
                held_members=all_members-known_members, full_pr_body_checked=False, remote_stage=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root', 'tree-json', 'public-root', 'supplied-source-json'):
        parser.add_argument('--'+name, type=Path, required=True)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--output', type=Path)
    mode.add_argument('--verify', type=Path)
    args = parser.parse_args()
    result = expected(args.reference_root.resolve(), args.tree_json.resolve(),
                      args.public_root.resolve(), args.supplied_source_json.resolve())
    raw = (json.dumps(result, ensure_ascii=False, indent=2, sort_keys=True)+'\n').encode()
    # Both output and verification must retain the independently observed
    # exact bytes. The shared JSON comparator does not accept byte strings.
    equal(digest(raw),'d307de8efe642070c21327208f8e4c3f58de12c013a5dec00e23ed70a704302b')
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open('xb') as stream:
            stream.write(raw)
    print(json.dumps(dict(sha256=digest(raw), source_cases=79, source_members=168,
                          ordinary_branches=69, ordinary_members=155, held_branches=10,
                          held_members=13, external_operations=0)))


if __name__ == '__main__':
    main()
