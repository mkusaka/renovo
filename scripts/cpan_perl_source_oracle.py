"""Fixed ordinary CPAN module literal Perl versioning source.

Only quoted module declarations and synthetic in-memory CPAN release labels.
Actual pinned pure version comparison, extraction, lookup, scratch ordinary
literal update and fresh plan; no Perl project, package manager, worker,
registry, credential or external operation.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from best_practices_oracle import equal
from compare import REVISION, require
from groups_oracle import verify

SPECS = {
    'lib/modules/versioning/perl/index.spec.ts': '6da6c8e5453e13dfa744774136c672b4fa337a32a9d265de839363f2f293ca45',
    'lib/modules/manager/cpanfile/extract.spec.ts': '7ed671ea6c22a3367ad303cfa6821b763b7ad272cfdbce39423a7ce56d8ecf5a',
}
NOW = 1727740800
FILE = 'cpanfile'


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def numeric(raw):
    parts=raw.split('.')
    if len(parts)==2:
        whole,fraction=parts
        fraction=fraction.ljust(6,'0')
        return [int(whole),int(fraction[:3]),int(fraction[3:])]
    return [int(part) for part in parts]


def source_components(raw):
    # GenericVersioningApi exposes a missing coordinate as null; only
    # comparison pads the shorter release tuple with numeric zero.
    parts=raw.split('.')
    rank=numeric(raw)
    return [rank[0],rank[1],None] if len(parts)==2 and len(parts[1])<=3 else rank


def cases():
    rows=[]
    def add(label,name,current,releases,target,quote="'",held=False):
        source=f"# keep {current}\r\nrequires '{name}', {quote}{current}{quote};\r\n"
        changed=source.replace(f"{quote}{current}{quote};",f"{quote}{target}{quote};") if target else None
        rows.append(dict(label=label,name=name,current=current,releases=releases,target=target,
                         content=source,expected_after=changed,held=held,ordered=sorted(releases,key=numeric)))
    add('decimal-minor','URI','1.59',['1.6','1.59','1.61'],'1.61')
    add('decimal-order','URI','1.10',['1.9','1.2','1.10'],'1.9','"')
    add('decimal-patch','Example::Tool','1.002003',['1.002004','1.002003'],'1.002004')
    add('decimal-to-dotted','Example::Tool','1.002003',['1.2.4','1.002003'],'1.2.4')
    add('dotted-to-decimal','Example::Tool','1.2.3',['1.002004','1.2.3'],'1.002004')
    add('zero-major-decimal','HTTP::Tiny','0.034',['0.035','0.034'],'0.035')
    add('head-unchanged','URI','1.9',['1.10','1.9'],'1.9')
    add('equal-rank-alias-held','Example::Tool','1.002003',['1.002003','1.002004','1.2.4'],None,held=True)
    return rows


PROBE = r'''
import {readFileSync,writeFileSync} from 'node:fs';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {extractPackageFile} from './lib/modules/manager/cpanfile/index.ts';
import {api as perl} from './lib/modules/versioning/perl/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
const {now,cases,file}=JSON.parse(readFileSync(0,'utf8'));
const manager='cpanfile';
Settings.defaultZone='utc';Settings.now=()=>now*1000;mock.timers.enable({apis:['Date'],now:now*1000});
await init();GlobalConfig.set({localDir:process.env.HOME});
const ds=getDatasourceFor('cpan');const oldReleases=ds.getReleases,oldDigest=ds.getDigest;
let active=null,lookups=0;const rows=[];
ds.getReleases=async cfg=>{
 if(!active||cfg.packageName!==active.name)throw Error('unexpected fixed lookup '+cfg.packageName);
 lookups++;
 return {releases:active.releases.map(version=>({version,releaseTimestamp:'2024-09-24T00:00:00.000Z'}))};
};
ds.getDigest=async()=>{throw Error('unexpected digest lookup');};
const describe=d=>({name:d.depName,packageName:d.packageName,datasource:d.datasource,current:d.currentValue,replaceString:d.replaceString??null});
async function lookup(content){
 reset();const prior=lookups;const pkg=extractPackageFile(content,file);
 if(pkg?.deps.length!==1)throw Error('unexpected ordinary module count');
 const [dep]=pkg.deps;normalizeDepNames(dep);
 if(dep.depName!==active.name||dep.packageName!==active.name||dep.datasource!=='cpan'||dep.depType||dep.currentDigest||dep.skipReason||dep.replaceString!==undefined)throw Error('unexpected ordinary CPAN dependency');
 const config={...getManagerConfig(getConfig(),manager),...dep,manager,packageFile:file,versioning:'perl',rangeStrategy:'replace',ignoreUnstable:true,pinDigests:false};
 const {err,val}=(await lookupUpdates(config)).unwrap();
 if(err||!val||val.warnings.length||val.skipReason||lookups!==prior+1||val.updates.some(u=>u.newDigest||u.pendingChecks||u.isLockfileUpdate))throw Error('unexpected ordinary lookup');
 const ready=val.updates.filter(u=>u.newValue!==dep.currentValue);
 return {config,ready,observation:{...describe(dep),lookupCurrent:val.currentVersion,updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType}))}};
}
try{
 for(const c of cases){active=c;
  const path=process.env.HOME+'/'+file;writeFileSync(path,c.content);
  const comparison={ordered:[...c.releases].sort(perl.sortVersions.bind(perl)),valid:c.releases.map(v=>perl.isVersion(v)),stable:c.releases.map(v=>perl.isStable(v)),components:c.releases.map(v=>[perl.getMajor(v),perl.getMinor(v),perl.getPatch(v)])};
  const first=await lookup(c.content);
  if(c.held){rows.push({label:c.label,comparison,first:first.observation,held:true});continue;}
  let after=c.content;
  if(first.ready.length>1)throw Error('multiple ordinary updates '+c.label);
  if(first.ready.length){
   const [u]=first.ready;after=await doAutoReplace({...first.config,...u,depIndex:0},c.content,false);
   if(typeof after!=='string'||after===c.content)throw Error('source literal update missing '+c.label);
  }
  if(readFileSync(path,'utf8')!==after)throw Error('scratch differs '+c.label);
  const fresh=await lookup(after);if(fresh.ready.length)throw Error('fresh plan still ready '+c.label);
  rows.push({label:c.label,comparison,first:first.observation,after,fresh:fresh.observation,held:false});
 }
}finally{ds.getReleases=oldReleases;ds.getDigest=oldDigest;}
console.log(JSON.stringify({rows,lookups}));
'''


def expected(root, observed_output=None):
    verify(root)
    for path, sha in SPECS.items():
        equal(digest((root / path).read_bytes()), sha)
    inputs = cases()
    with TemporaryDirectory() as dirname:
        work = Path(dirname)
        p = subprocess.run(['node', '--permission', '--allow-fs-read=.', f'--allow-fs-read={work}',
                            f'--allow-fs-write={work}', '--input-type=module', '-e', PROBE],
                           cwd=root, input=json.dumps(dict(now=NOW,cases=inputs,file=FILE)).encode(),
                           env=dict(PATH=os.environ['PATH'],HOME=dirname,LOG_LEVEL='fatal',RENOVATE_X_IGNORE_RE2='true',TZ='UTC'),
                           capture_output=True,timeout=180)
        if p.returncode:
            raise ValueError('fixed ordinary Perl source failed: '+p.stderr.decode(errors='replace')[-2500:])
    if observed_output is not None:
        with observed_output.open('xb') as stream: stream.write(p.stdout)
    source = json.loads(p.stdout)
    equal(source['lookups'], 15)
    changed = held = 0
    for c, row in zip(inputs, source['rows'], strict=True):
        equal([row['label'],row['held']], [c['label'],c['held']])
        comp = row['comparison']
        equal(comp, dict(ordered=c['ordered'],valid=[True]*len(c['releases']),
                         stable=[True]*len(c['releases']),components=[source_components(v) for v in c['releases']]))
        first = row['first']
        equal([first['name'],first['packageName'],first['datasource'],first['replaceString'],first['current'],first['lookupCurrent']],
              [c['name'],c['name'],'cpan',None,c['current'],c['current']])
        ready = [u for u in first['updates'] if u['value']!=c['current']]
        if c['held']:
            require(len(ready)==1 and ready[0]['value'] in c['releases'][1:] and numeric(c['releases'][1])==numeric(c['releases'][2]))
            held += 1
            continue
        expected_updates = [c['target']] if c['target']!=c['current'] else []
        equal([u['value'] for u in ready], expected_updates)
        equal([u['version'] for u in ready], expected_updates)
        equal(row['after'],c['expected_after'])
        fresh = row['fresh']
        equal([fresh['name'],fresh['current'],fresh['lookupCurrent']], [c['name'],c['target'],c['target']])
        require(not any(u['value']!=c['target'] for u in fresh['updates']))
        changed += int(row['after']!=c['content'])
    equal((changed,held),(6,1))
    return dict(schema=1,revision=REVISION,specs=SPECS,fixed_now=NOW,file=FILE,
                synthetic_releases=True,inputs=inputs,source=source,changed=changed,
                ambiguous_held=held,actual_registry_verified=False,external_operations=0)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--reference-root',type=Path,required=True)
    p.add_argument('--observed-output',type=Path)
    mode=p.add_mutually_exclusive_group(required=True)
    mode.add_argument('--output',type=Path)
    mode.add_argument('--verify',type=Path)
    a=p.parse_args()
    raw=(json.dumps(expected(a.reference_root.resolve(),a.observed_output),ensure_ascii=False,sort_keys=True,indent=2)+'\n').encode()
    if a.verify: require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb') as stream: stream.write(raw)
    print(json.dumps(dict(sha256=digest(raw),source_cases=8,lookups=15,changed=6,held=1,external_operations=0)))


if __name__=='__main__': main()
