"""Compare the existing ordinary native extract/plan/patch/fresh CLI.

All data comes from the independently observed fixed source fixture. The
same original JSONC comments, whitespace and byte positions must be retained.
No actual registry, Git, PR, worker, or external operation.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
from best_practices_oracle import equal

ROOT=Path(__file__).resolve().parents[1]
FIXTURE=ROOT/'fixtures/custom-jsonata-jsonc.reference.json'
SHA='2cf3e06e3c23e6c3e1de9127f4559e7f0aa73dc3ec2faa94a95bb0a029a15ac7'


def check(binary):
    raw=FIXTURE.read_bytes();equal(hashlib.sha256(raw).hexdigest(),SHA);source=json.loads(raw);count=changed=empty=0
    for c,row in zip(source['inputs'],source['source']['rows'],strict=True):
        equal(c['label'],row['label']);key=f"npm:{c.get('package','')}"
        conf=json.dumps(dict(customManagers=[c['manager']],enabledManagers=['custom.jsonata']))
        releases={key:list(dict.fromkeys([c['current'],c['target']]))} if c['category']=='ordinary' else {}
        def run(cmd,content,*args):
            payload=dict(config=conf,releases=releases,files={c['file']:content})
            p=subprocess.run([binary,cmd,*args],input=json.dumps(payload).encode(),env={},timeout=60,capture_output=True)
            if p.returncode or p.stderr:raise ValueError(f"{c['label']} {cmd}: {p.stderr.decode(errors='replace')}")
            return json.loads(p.stdout)
        if c['category']=='empty':
            equal(run('extract',c['content']),[]);plan=run('plan',c['content']);equal(plan['dependencies'],0);equal(plan['groups'],[]);equal(plan['warnings'],[]);empty+=1;continue
        def dep(obs):return dict(manager='custom.jsonata',file=c['file'],name=obs['name'],datasource=obs['datasource'],current=obs['current'])
        equal(run('extract',c['content']),[dep(row['first'])]);plan=run('plan',c['content']);equal(plan['dependencies'],1);equal(plan['warnings'],[])
        updates=[u for g in plan['groups']for job in g['jobs']for u in job['updates']]
        expected=[dict(dep=dep(row['first']),next=u['value'])for u in row['first']['updates']if not u['pending']and not u['lockOnly']and u['value']!=row['first']['current']]
        equal(updates,expected)
        if expected:
            equal(run('patch',c['content'],key),{c['file']:row['after']});changed+=1
        else:equal(c['content'],row['after'])
        equal(run('extract',row['after']),[dep(row['fresh'])]);fresh=run('plan',row['after'])
        equal(fresh['dependencies'],1);equal(fresh['groups'],[]);equal(fresh['warnings'],[]);count+=1
    equal((count,changed,empty),(5,4,1));return dict(native_cases=6,ordinary_cases=count,changed=changed,empty=empty,external_operations=0)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);a=p.parse_args();print(json.dumps(check(a.binary.resolve())))


if __name__=='__main__':main()
