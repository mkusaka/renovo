"""Freeze previously measured ordinary source member merge flags.

The retained exact source member identities are joined against the original
flattened source rows. No source/SCM/merge worker is run by this script.
"""
import argparse
import hashlib
import json
from pathlib import Path

from best_practices_oracle import equal
from compare import require
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_source_internal_checks_oracle import app_table


def freeze():
    original = fixture('branch-witness.reference.json', SOURCE_SHA)
    table = app_table()
    result = []
    for scope in table['scopes']:
        project = scope['project']
        for point, source in zip(scope['scenarios'], original['results'][project]['branch_witness'], strict=True):
            equal(point['scenario'], source['scenario'])
            groups = []
            for group in point['groups']:
                expected = group['group']
                branch, = [b for b in source['branches'] if b['name'] == expected['name']]
                flags = []
                for member, update in zip(branch['members'], expected['updates'], strict=True):
                    equal([member['file'], member['name'], member['current_value'], member['value']],
                          [update['dep']['file'], update['dep']['name'], update['dep']['current'], update['next']])
                    flattened, = [r for r in source['flattened'] if r['source_branch_name'] == branch['name']
                                  and all(r.get(key) == value for key, value in member.items())]
                    flags.append(dict(automerge=flattened['source_automerge'],
                                      platform=flattened['source_platform_automerge'],
                                      pr=flattened['source_automerge_type'] == 'pr'))
                    equal(flags[-1], dict(automerge=branch['auto'], platform=branch['platform'], pr=branch['mode'] == 'pr'))
                groups.append(dict(name=expected['name'], flags=flags))
            result.append(dict(source_observation_sha256=point['observation_sha256'], groups=groups))
    equal(sum(len(p['groups']) for p in result), 38)
    equal(sum(len(g['flags']) for p in result for g in p['groups']), 57)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--output', type=Path); mode.add_argument('--verify', type=Path)
    args = parser.parse_args()
    raw = (json.dumps(freeze(), indent=2, sort_keys=True) + '\n').encode()
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open('xb') as f:
            f.write(raw)
    print(hashlib.sha256(raw).hexdigest())


if __name__ == '__main__':
    main()
