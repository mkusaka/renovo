"""Project only measured ordinary source group branch limits into native input facts."""
import argparse
import hashlib
import json
from pathlib import Path
from best_practices_oracle import equal
from compare import require
from original_source_branch_capacity_oracle import canonical, ledgers
from original_source_internal_checks_oracle import app_table

SOURCE_SHA='6dff134c1c46ffc6b9a40ee4445ca4aee5b66a122aee1e090d3fec2fbfb01cca'


def freeze(raw):
    equal(hashlib.sha256(raw).hexdigest(),SOURCE_SHA);source=json.loads(raw)
    values=ledgers(source);equal(len(values),20);equal(hashlib.sha256(canonical(values)).hexdigest(),source['ordinary_source_conditions_sha256'])
    equal(sum(len(c['rows'])for c in values),318)
    for case,actual in zip(values,source['ordinary_source_conditions'],strict=True):
        equal(case['name'],actual['name']);equal(len(case['existing']),actual['count']);existing=set(case['existing'])
        expected=[dict(source_branch=r['source_branch'],existing=r['source_branch']in existing,branch_limit=r['ordinary_branch_limit'],
                    hold=r['source_branch']not in existing and r['ordinary_branch_limit']>0 and len(existing)>=r['ordinary_branch_limit'])for r in case['rows']]
        equal(expected,actual['decisions'])
    points=[]
    for scope in app_table()['scopes']:
        for point,case in zip(scope['scenarios'],source['projects'][scope['project']]['cases'],strict=True):
            equal([point['scenario'],point['observation_sha256']],[case['scenario'],case['source_observation_sha256']])
            equal(point['source_roster_order'],[r['source_branch']for r in case['rows']]);rows={r['source_branch']:r for r in case['rows']}
            groups=[]
            for group in point['groups']:
                name=group['group']['name'];require(name in case['represented']);r=rows[name]
                equal(len(r['members']),len(group['members']));groups.append(dict(name=name,branch_limit=r['ordinary_branch_limit']))
            points.append(dict(source_observation_sha256=point['observation_sha256'],source_roster_order=point['source_roster_order'],groups=groups))
    equal(len(points),6);equal(sum(len(p['groups'])for p in points),38);return points


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--source',type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();raw=(json.dumps(freeze(a.source.read_bytes()),sort_keys=True,indent=2)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb')as f:f.write(raw)
    print(hashlib.sha256(raw).hexdigest())

if __name__=='__main__':main()
