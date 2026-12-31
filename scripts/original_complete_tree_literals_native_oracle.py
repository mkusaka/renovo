"""Compare typed native original-tree literal sequences to fixed source bytes.
No external artifact generation, runtime execution or lock worker is implied.
"""
import argparse
from collections import Counter
import copy
import json
from pathlib import Path
import subprocess
from best_practices_oracle import PI, equal
from compare import REVISION, load, require
from original_complete_tree_source_oracle import inputs, read_prior
from original_complete_tree_candidates_native_oracle import (
    CATALOG_SHA, fixture, payload, compare,
)

COMMAND = 'inspect-best-practices-original-complete-tree-literals'
SOURCE_SHA = '2c10e4b2cf0664efda6cc8df2f050e9b8e26544441a7f6ccc84cd0e5e1fdd85f'


def invoke(binary, q, valid=True):
    proc = subprocess.run([binary, COMMAND], input=json.dumps(q).encode(),
                          env={}, capture_output=True, timeout=180)
    if not valid:
        require(proc.returncode != 0 and not proc.stdout)
        return None
    if proc.returncode or proc.stderr:
        raise ValueError(f'complete-tree literal rejected: {proc.stderr.decode(errors="replace")}')
    return load(proc.stdout)


def checked_report(report, complete):
    require(not report['artifact_complete'] and not report['executable'])
    equal(report['finite_complete_tree_literal_review_complete'], complete)
    if not complete:
        equal(report['source_literal_artifact_witness'], [])
        require(not report['candidates']['finite_complete_tree_source_candidate_complete'])


def compare_literal(report, expected):
    checked_report(report, True)
    source = expected['source_literal_artifact_witness']
    counts = Counter()
    equal(report['all_source_literal_sequences_complete'], all(b['source_literal_sequence_complete'] for b in source))
    for native, witness in zip(report['source_literal_artifact_witness'], source, strict=True):
        holds = native['operational_holds']
        require(holds)
        # Every literal step, old/new digest and complete changed file content.
        try:
            equal({k: native[k] for k in witness}, witness)
        except (ValueError, AssertionError) as e:
            # Emit failed branch and field names, not a huge workflow dump.
            raise ValueError(f'{witness["branch"]} literal diff: '
                             f'{[k for k in witness if native[k] != witness[k]]}') from e
        if any(s['type'] == 'replacement' for s in witness['steps']):
            require('held_regex_renamed_directive_but_old_tool_commands' in holds)
        if not witness['source_literal_sequence_complete']:
            require('held_source_literal_edit_failed' in holds)
        if any(s['status'] == 'held_lock_worker_not_invoked' for s in witness['steps']):
            require('held_lock_worker_not_invoked' in holds)
        counts.update(branches=1, steps=len(witness['steps']),
                      changed_files=len(witness['changed_files']),
                      source_literal_complete=int(witness['source_literal_sequence_complete']))
        counts.update(s['status'] for s in witness['steps'])
    return counts


def native(root, tree, public, prior_path, binary):
    prior = read_prior(prior_path)
    catalog = fixture('catalogs.reference.json', CATALOG_SHA)
    source = fixture('literal-artifacts.reference.json', SOURCE_SHA)
    totals = Counter()
    tree_text = tree.read_text()
    recommended = (root / 'lib/data/monorepo.json').read_text()
    base = None
    for project, (_, _, files) in inputs(tree, public).items():
        cases = catalog['results'][project]
        expected = {x['scenario']: x for x in source['results'][project]['branch_witness']}
        for case in cases['cases']:
            q = payload(project, files, tree_text, prior, recommended, case, cases['now'])
            try:
                report = invoke(binary, q)
                compare(report['candidates'], q, expected[case['name']])
                totals.update(compare_literal(report, expected[case['name']]))
            except Exception as e:
                raise ValueError(f'{project}/{case["name"]}: {e}') from e
            if project == PI and case['name'] == 'mixed_age':
                base = (q, report)
    equal(dict(totals), dict(branches=79, steps=168, changed_files=89,
                             source_literal_complete=78, changed=158,
                             held_lock_worker_not_invoked=9,
                             held_source_literal_edit_failed=1))
    require(base is not None)
    original, report = base
    for kind in ('tree', 'candidate', 'missing_node', 'stale_action', 'response_order', 'deny_trusted'):
        q = copy.deepcopy(original)
        responses = q['observed']['responses']
        if kind == 'tree':
            q['extraction']['tree_fixture'] += ' '
        elif kind == 'candidate':
            # No serialized candidate, arbitrary changed file or edit list input.
            q['candidate'] = report['candidates']
        elif kind == 'missing_node':
            responses[:] = [r for r in responses if r['key']['datasource'] != 'node-version']
        elif kind == 'stale_action':
            next(r for r in responses if r['key']['datasource'] == 'github-tags')['response']['response']['observed_at'] -= 1
        elif kind == 'response_order':
            responses.reverse()
        elif kind == 'deny_trusted':
            q['trusted']['policy']['automerge'] = False
        checked = invoke(binary, q, valid=kind not in ('tree', 'candidate'))
        if kind in ('missing_node', 'stale_action'):
            checked_report(checked, False)
        elif kind in ('response_order', 'deny_trusted'):
            checked_report(checked, True)
            equal(checked['source_literal_artifact_witness'], report['source_literal_artifact_witness'])
    return dict(revision=REVISION, source_native_differences=0, **totals,
                negative_controls=6, actual_registry_verified=False,
                artifact_complete=False, executable=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root', 'tree-json', 'public-root', 'supplied-source-json', 'binary'):
        parser.add_argument('--' + name, required=True, type=Path)
    args = parser.parse_args()
    print(json.dumps(native(args.reference_root, args.tree_json, args.public_root,
                            args.supplied_source_json, args.binary), indent=2))


if __name__ == '__main__':
    main()
