"""Positive-only offline versioned plan/peer contributor replay."""
import argparse
import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from contract_acceptance import ROOT, PATCH, NPM_SOURCE, consume, expected_plan, command, frame, peer, check_provider
from compare import load, require

def check(binary):
    original=(ROOT/'fixtures/mixed.json').read_bytes()
    snapshot=load(original)
    reverse=dict(reversed(tuple(snapshot.items())))
    reverse['files']=dict(reversed(tuple(snapshot['files'].items())))
    reverse['releases']=dict(reversed(tuple(snapshot['releases'].items())))
    with TemporaryDirectory(prefix='renovo-positive-contract-') as directory:
        initial=command(binary,directory,['plan'],original)
        updates=consume(initial)
        for data in (original,json.dumps(snapshot,sort_keys=True).encode(),json.dumps(reverse).encode()):
            require(command(binary,directory,['plan'],data)==initial)
        evidence=load(command(binary,directory,['plan-evidence'],original))
        for key,expected in (('complete',True),('schedule_filtered',False),('unusable_catalog',False)):
            require(evidence.pop(key) is expected)
        require(evidence==expected_plan())
        require(load(command(binary,directory,['patch','weekly'],original))==PATCH)
        for i,update in enumerate(updates):
            path=update['dep']['file']
            require(frame(binary,directory,i,dict(op='edit',contents=snapshot['files'][path],update=update))==dict(Ok=dict(op='edit',contents=PATCH[path])))
        fresh=dict(snapshot,files=PATCH)
        require(load(command(binary,directory,['plan'],json.dumps(fresh).encode()))==dict(dependencies=2,groups=[],schema=1,warnings=[]))
        npm=dict(files={'package.json':NPM_SOURCE},config="{groupName:'local-only'}",releases={'npm:alpha':['1.1.0'],'npm:beta':['1.2.0']})
        provider=peer(directory,'normal',ROOT/'tests/support/provider.py')
        result=check_provider(binary,provider,directory,json.dumps(npm,ensure_ascii=False).encode())
        require(result.returncode==0 and not result.stderr)
        require(load(result.stdout)==dict(schema=1,manifests=1,dependencies=2,custom_dependencies=0,groups=1,edits=2))
        provider=peer(directory,'requirements',ROOT/'examples/provider_requirements.py')
        py=dict(config='{}',files={'requirements.txt':'sample[cli] == 1.2.3 # keep\r\n'},releases={'pypi:sample':['1.2.4']})
        result=check_provider(binary,provider,directory,json.dumps(py).encode())
        require(result.returncode==0 and not result.stderr)
        require(load(result.stdout)==dict(schema=1,manifests=1,dependencies=1,custom_dependencies=0,groups=1,edits=1))
        page={'op':'releases','datasource':'pypi','body':'{"releases":{"1.2.4":[{}],"1.2.3":[{}]}}'}
        expected=dict(Ok=dict(op='releases',versions=['1.2.3','1.2.4']))
        require(frame(binary,directory,31,page)==expected)
        require(frame(provider,directory,31,page)==expected)
    return dict(schema=1,plan_sha256=hashlib.sha256(initial).hexdigest(),repeat_plan_bytes=3,serialized_updates=2,exact_patch_files=2,empty_replan=1,independent_peers=2,normal_release_frame_peers=2,negative_or_security_checks_run=False,external_registry=False,external_operations=0)

if __name__=='__main__':
    a=argparse.ArgumentParser(description=__doc__)
    a.add_argument('--binary',required=True,type=Path)
    print(json.dumps(check(a.parse_args().binary.resolve(strict=True)),sort_keys=True))
