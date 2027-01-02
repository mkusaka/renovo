"""Fixed ordinary GitLab repository include tags: semver-coerced source.

Only inert repository-include literals and synthetic in-memory GitLab release
labels are used. Actual pinned pure version comparison, extraction, lookup,
scratch literal update and fresh plan; no GitLab transport, Git, worker,
remote component execution, registry or credential access.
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
    'lib/modules/versioning/semver-coerced/index.spec.ts': '28064496bb054b3122a4c64c065aeba4fda76a27390b3267f6d9f9abd720e1fa',
    'lib/modules/manager/gitlabci-include/extract.spec.ts': 'eafa48cb37a346130b078430706bfddfceacb99e13c7965386d4fab5c1457de4',
}
NOW = 1727740800
NAME = 'team/fixture'
FILE = '.gitlab-ci.yml'


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def numeric(raw):
    parts = [int(value) for value in raw.removeprefix('v').split('.')]
    return parts + [0] * (3 - len(parts))


def cases():
    rows = []
    def add(label, current, releases, target, quote="'", held=False):
        original = (f"# keep this version {current}\r\ninclude:\r\n"
                    f"  - project: {NAME}\r\n    ref: {quote}{current}{quote}\r\n"
                    "    file: /templates.yml\r\n")
        replacement = original.replace(f"ref: {quote}{current}{quote}", f"ref: {quote}{target}{quote}") if target else None
        rows.append(dict(label=label, current=current, releases=releases, target=target,
                         content=original, expected_after=replacement,
                         held=held, ordered=sorted(releases, key=numeric)))
    add('padded-date', '2026.08.01', ['2026.08.07', '2026.08.01', '2026.08.03'], '2026.08.07', '')
    add('padded-v-tag', 'v01.02.03', ['v01.02.04', 'v01.02.03'], 'v01.02.04', '"')
    add('short-minor', '1.2', ['1.3', '1.2', '1.4'], '1.4')
    add('short-major', 'v1', ['v2', 'v1'], 'v2', '')
    add('observed-v-added', '1.2.3', ['v1.2.4', '1.2.3'], 'v1.2.4', '')
    add('observed-v-removed', 'v1.2.3', ['1.2.4', 'v1.2.3'], '1.2.4', '')
    add('head-unchanged', '2.0.0', ['1.9.9', '2.0.0'], '2.0.0', '')
    add('equal-rank-alias-held', '1.2.3', ['1.2.3', 'v1.2.4', '1.2.4'], None, '', held=True)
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
import {extractPackageFile} from './lib/modules/manager/gitlabci-include/index.ts';
import {api as coerced} from './lib/modules/versioning/semver-coerced/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
const {now,cases,name,file}=JSON.parse(readFileSync(0,'utf8'));
const manager='gitlabci-include';
Settings.defaultZone='utc';Settings.now=()=>now*1000;mock.timers.enable({apis:['Date'],now:now*1000});
await init();GlobalConfig.set({localDir:process.env.HOME});
const ds=getDatasourceFor('gitlab-tags');const oldReleases=ds.getReleases,oldDigest=ds.getDigest;
let active=null,lookups=0;const rows=[];
ds.getReleases=async cfg=>{
 if(!active||cfg.packageName!==name)throw Error('unexpected fixed lookup '+cfg.packageName);
 lookups++;
 return {releases:active.releases.map(version=>({version,releaseTimestamp:'2024-09-24T00:00:00.000Z'}))};
};
ds.getDigest=async()=>{throw Error('unexpected digest lookup');};
const describe=d=>({name:d.depName,packageName:d.packageName,datasource:d.datasource,kind:d.depType,current:d.currentValue,replaceString:d.replaceString});
async function lookup(content){
 reset();const prior=lookups;const pkg=extractPackageFile(content,file);
 if(pkg?.deps.length!==1)throw Error('unexpected ordinary include count');
 const [dep]=pkg.deps;normalizeDepNames(dep);
 if(dep.depName!==name||dep.packageName!==name||dep.datasource!=='gitlab-tags'||dep.depType!=='repository'||dep.currentDigest||dep.skipReason||!dep.replaceString)throw Error('unexpected include dependency');
 const config={...getManagerConfig(getConfig(),manager),...dep,manager,packageFile:file,versioning:'semver-coerced',rangeStrategy:'replace',ignoreUnstable:true,pinDigests:false};
 const {err,val}=(await lookupUpdates(config)).unwrap();
 if(err||!val||val.warnings.length||val.skipReason||lookups!==prior+1||val.updates.some(u=>u.newDigest||u.pendingChecks||u.isLockfileUpdate))throw Error('unexpected ordinary lookup');
 const ready=val.updates.filter(u=>u.newValue!==dep.currentValue);
 return {config,ready,observation:{...describe(dep),lookupCurrent:val.currentVersion,updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType}))}};
}
try{
 for(const c of cases){active=c;
  const path=process.env.HOME+'/'+file;writeFileSync(path,c.content);
  const comparison={ordered:[...c.releases].sort(coerced.sortVersions),valid:c.releases.map(v=>coerced.isVersion(v)),stable:c.releases.map(v=>coerced.isStable(v)),components:c.releases.map(v=>[coerced.getMajor(v),coerced.getMinor(v),coerced.getPatch(v)])};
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


def expected(root):
    verify(root)
    for path, sha in SPECS.items():
        equal(digest((root / path).read_bytes()), sha)
    inputs = cases()
    with TemporaryDirectory() as dirname:
        work = Path(dirname)
        p = subprocess.run(['node', '--permission', '--allow-fs-read=.', f'--allow-fs-read={work}',
                            f'--allow-fs-write={work}', '--input-type=module', '-e', PROBE],
                           cwd=root, input=json.dumps(dict(now=NOW,cases=inputs,name=NAME,file=FILE)).encode(),
                           env=dict(PATH=os.environ['PATH'],HOME=dirname,LOG_LEVEL='fatal',RENOVATE_X_IGNORE_RE2='true',TZ='UTC'),
                           capture_output=True,timeout=180)
        if p.returncode:
            raise ValueError('fixed semver-coerced source failed: '+p.stderr.decode(errors='replace')[-2500:])
    source = json.loads(p.stdout)
    equal(source['lookups'], 15)
    changed = held = 0
    for c, row in zip(inputs, source['rows'], strict=True):
        equal([row['label'],row['held']], [c['label'],c['held']])
        comp = row['comparison']
        equal(comp, dict(ordered=c['ordered'],valid=[True]*len(c['releases']),
                         stable=[True]*len(c['releases']),components=[numeric(v) for v in c['releases']]))
        first = row['first']
        equal([first['name'],first['packageName'],first['datasource'],first['kind'],first['current'],first['lookupCurrent']],
              [NAME,NAME,'gitlab-tags','repository',c['current'],c['current']])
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
        equal([fresh['name'],fresh['current'],fresh['lookupCurrent']], [NAME,c['target'],c['target']])
        require(not any(u['value']!=c['target'] for u in fresh['updates']))
        changed += int(row['after']!=c['content'])
    equal((changed,held),(6,1))
    return dict(schema=1,revision=REVISION,specs=SPECS,fixed_now=NOW,name=NAME,file=FILE,
                synthetic_releases=True,inputs=inputs,source=source,changed=changed,
                ambiguous_held=held,actual_registry_verified=False,external_operations=0)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--reference-root',type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True)
    mode.add_argument('--output',type=Path)
    mode.add_argument('--verify',type=Path)
    a=p.parse_args()
    raw=(json.dumps(expected(a.reference_root.resolve()),ensure_ascii=False,sort_keys=True,indent=2)+'\n').encode()
    if a.verify: require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb') as stream: stream.write(raw)
    print(json.dumps(dict(sha256=digest(raw),source_cases=8,lookups=15,changed=6,held=1,external_operations=0)))


if __name__=='__main__': main()
