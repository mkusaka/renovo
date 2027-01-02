"""Compare ordinary CPAN Perl fixed source cases through native CLI."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from best_practices_oracle import equal
from compare import require

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / 'fixtures/cpan-perl.reference.json'
SHA = '0b9b6d18b1a0fd67f42d8104af14a98b8a552943d479f2eb131c3ebae0a57720'


def check(binary):
    raw = FIXTURE.read_bytes()
    equal(hashlib.sha256(raw).hexdigest(), SHA)
    data = json.loads(raw)
    path=data['file']
    cfg=json.dumps(dict(packageRules=[dict(matchManagers=['cpanfile'],matchDatasources=['cpan'],versioning='perl',rangeStrategy='replace')]))
    ordinary=changed=held=legacy=0
    for c,row in zip(data['inputs'],data['source']['rows'],strict=True):
        equal(c['label'],row['label']);name=c['name'];key='cpan:'+name
        def run(cmd,content,*args,config=cfg,hold=False):
            payload=dict(config=config, files={path:content}, releases={key:c['releases']})
            p=subprocess.run([binary,cmd,*args],input=json.dumps(payload).encode(),env={},timeout=60,capture_output=True)
            if hold:
                require(p.returncode==1 and not p.stdout and p.stderr)
                return None
            if p.returncode or p.stderr:
                raise ValueError(f"{c['label']} {cmd}: {p.stderr.decode(errors='replace')}")
            return json.loads(p.stdout)
        def dep(current):
            return dict(manager='cpanfile',file=path,name=name,datasource='cpan',current=current)
        equal(run('extract',c['content']),[dep(c['current'])])
        if c['held']:
            run('plan',c['content'],hold=True)
            held+=1
            continue
        plan=run('plan',c['content'])
        equal(plan['dependencies'],1)
        equal(plan['warnings'],[])
        updates=[u for g in plan['groups'] for job in g['jobs'] for u in job['updates']]
        expected=[dict(dep=dep(c['current']),next=u['value']) for u in row['first']['updates'] if u['value']!=c['current']]
        equal(updates,expected)
        if expected:
            equal(len(plan['groups']),1)
            equal(run('patch',c['content'],plan['groups'][0]['name']),{path:row['after']})
            changed+=1
        else:
            equal(c['content'],row['after'])
        equal(run('extract',row['after']),[dep(c['target'])])
        replay=run('plan',row['after'])
        equal([replay['dependencies'],replay['groups'],replay['warnings']],[1,[],[]])
        if c['label'] in ('decimal-minor','decimal-order','decimal-patch','decimal-to-dotted','zero-major-decimal','head-unchanged'):
            default=run('plan',c['content'],config='{}')
            equal(default['groups'],[])
            equal(default['warnings'],[key+': unsupported current version'])
            run('patch',c['content'],key,config='{}',hold=True)
            legacy+=1
        ordinary+=1
    equal((ordinary,changed,held,legacy),(7,6,1,6))
    return dict(native_cases=8,ordinary=ordinary,changed=changed,held=held,legacy_default_held=legacy,external_operations=0)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary',type=Path,required=True)
    args=p.parse_args()
    print(json.dumps(check(args.binary.resolve())))


if __name__=='__main__': main()
