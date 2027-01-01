"""Project measured ordinary source all-app history into the existing typed runtime table."""
import argparse
import hashlib
import json
from pathlib import Path

from best_practices_oracle import equal
from compare import require
from original_all_app_closed_history_source_oracle import canonical, conditional_cases
from original_source_internal_checks_oracle import app_table

SOURCE_SHA = '716461cd2558a6c37314006cb45cfda03ef1f554e69df2530e3f01e96bf84af2'


def freeze(raw):
    equal(hashlib.sha256(raw).hexdigest(), SOURCE_SHA)
    source = json.loads(raw)
    equal(source['ordinary_source_conditional_cases'], 76)
    equal(hashlib.sha256(canonical(conditional_cases(source))).hexdigest(), source['ordinary_source_conditional_cases_sha256'])
    entries = []
    for scope in app_table()['scopes']:
        for point, case in zip(scope['scenarios'], source['projects'][scope['project']]['cases'], strict=True):
            equal(case['scenario'], point['scenario']); equal(case['observation_sha256'], point['observation_sha256'])
            sealed = dict(case); presentation = sealed.pop('presentation_sha256')
            equal(hashlib.sha256(canonical(sealed)).hexdigest(), presentation)
            for group in point['groups']:
                group = group['group']
                row, = [r for r in case['rows'] if r['source_branch'] == group['name']]
                require(group['name'] in case['represented'])
                old = None
                if row['branch_prefix_old'] != row['branch_prefix']:
                    require(isinstance(row['branch_prefix_old'], str))
                    old = row['source_branch'].replace(row['branch_prefix'], row['branch_prefix_old'], 1)
                entries.append(dict(source_observation_sha256=point['observation_sha256'],
                    source_presentation_sha256=presentation, local_base=scope['local_base'], group=group,
                    branch=row['source_branch'], target_branch=row['base_branch'], pr_title=row['pr_title'],
                    old_branch=old, recreate_closed=row['recreate_closed']))
    equal(len(entries), 38); equal(sum(e['recreate_closed'] for e in entries), 9)
    return dict(schema=1, entries=entries)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--source',type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();raw=(json.dumps(freeze(a.source.read_bytes()),indent=2,sort_keys=True,ensure_ascii=False)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb') as f:f.write(raw)
    print(hashlib.sha256(raw).hexdigest())


if __name__=='__main__':
    main()
