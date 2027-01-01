"""Project measured ordinary branch/member labels into exact typed source scopes."""
import argparse
import hashlib
import json
from pathlib import Path
from best_practices_oracle import equal
from compare import require
from original_all_app_manual_stop_source_oracle import HISTORY_SHA, canonical, cases, labels
from original_complete_tree_candidates_native_oracle import fixture
from original_source_internal_checks_oracle import app_table

SOURCE_SHA='a1ce9587b70b9a4864987e73b83f81d13a2f9b6d4e2496d48f1838a79e444828'


def freeze(raw):
    equal(hashlib.sha256(raw).hexdigest(),SOURCE_SHA);source=json.loads(raw)
    history=fixture('branch-history-all-app.reference.json',HISTORY_SHA)
    equal(source['ordinary_source_conditional_cases'],228)
    equal(hashlib.sha256(canonical(cases(source,history))).hexdigest(),source['ordinary_source_conditional_cases_sha256'])
    entries=[]
    for scope in app_table()['scopes']:
        for point,case,previous in zip(scope['scenarios'],source['projects'][scope['project']]['cases'],history['projects'][scope['project']]['cases'],strict=True):
            equal([point['scenario'],point['observation_sha256']],[case['scenario'],case['source_observation_sha256']])
            equal(case['source_presentation_sha256'],previous['presentation_sha256'])
            for group in point['groups']:
                name=group['group']['name'];row,=[r for r in case['rows'] if r['source_branch']==name]
                require(name in case['represented']);labels(row)
                equal(len(row['members']),len(group['members']))
                for member in row['members']:labels(member)
                entries.append(dict(source_observation_sha256=point['observation_sha256'],source_presentation_sha256=case['source_presentation_sha256'],
                    group=name,rebase_label=row['rebase_label'],stop_updating_label=row['stop_updating_label']))
    equal(len(entries),38);return entries


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--source',type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();raw=(json.dumps(freeze(a.source.read_bytes()),indent=2,sort_keys=True)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb')as f:f.write(raw)
    print(hashlib.sha256(raw).hexdigest())


if __name__=='__main__':main()
