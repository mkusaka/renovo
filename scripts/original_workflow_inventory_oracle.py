"""Actual original Pi's pinned workflow extraction including non-update skip rows."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from best_practices_oracle import PI,ROOT,WORKFLOW,equal
from compare import REVISION,load,require
from groups_oracle import verify
from public_corpus import read_files
from public_pi_digest import ACTIONS

PROBE=r"""
import {readFileSync} from 'node:fs';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractPackageFile} from './lib/modules/manager/github-actions/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
const {dir,raw,workflow,path}=JSON.parse(readFileSync(0,'utf8'));
GlobalConfig.set({localDir:dir});const {config}=await resolveConfigPresets(json5.parse(raw));const full=mergeChildConfig(getConfig(),config);
const result=await extractPackageFile(workflow,path,getManagerConfig(full,'github-actions'));
for(const d of result.deps)normalizeDepNames(d);
console.log(JSON.stringify({rows:result.deps.map(d=>({dep_type:d.depType,name:d.depName,package_name:d.packageName,datasource:d.datasource,current_value:d.currentValue??null,current_digest:d.currentDigest??null,source_versioning:d.versioning??null,extract_version:d.extractVersion??null,skip_reason:d.skipReason??null,skip_stage:d.skipStage??null,lookup_eligible:!d.skipReason}))}));
"""


def capture(root,public):
    verify(root);inventory=load((ROOT/'fixtures/public-corpus.json').read_bytes());files=read_files(public/PI,{k:inventory[PI]['files'][k] for k in ('renovate.json5',WORKFLOW)})
    with TemporaryDirectory() as dirname:
        proc=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={dirname}','--input-type=module','-e',PROBE],cwd=root,env={'PATH':os.environ['PATH'],'TZ':'UTC','LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true'},input=json.dumps(dict(dir=dirname,raw=files['renovate.json5'],workflow=files[WORKFLOW],path=WORKFLOW)).encode(),capture_output=True,check=True,timeout=60)
    rows=load(proc.stdout)['rows'];equal(len(rows),5);pins=[r for r in rows if r['lookup_eligible']];skips=[r for r in rows if not r['lookup_eligible']]
    equal({r['name']:[r['current_value'],r['current_digest']] for r in pins},{k:list(v) for k,v in ACTIONS.items()});require(all(r['dep_type']=='action' and r['package_name']==r['name'] and r['datasource']=='github-tags' and r['source_versioning']=='github-actions' for r in pins))
    equal(skips,[dict(dep_type='github-runner',name='ubuntu',package_name='ubuntu',datasource='github-runners',current_value='latest',current_digest=None,source_versioning=None,extract_version=None,skip_reason='invalid-version',skip_stage=None,lookup_eligible=False),dict(dep_type='uses-with',name='node',package_name='actions/node-versions',datasource='github-releases',current_value=None,current_digest=None,source_versioning='node',extract_version=r'^(?<version>\d+\.\d+\.\d+)(-\d+)?$',skip_reason='unspecified-version',skip_stage='extract',lookup_eligible=False)])
    return dict(revision=REVISION,workflow_sha256=hashlib.sha256(files[WORKFLOW].encode()).hexdigest(),original_extracted_rows=5,eligible_pinned_actions=3,explicit_source_skips=2,rows=rows,actual_runtime_verified=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);a=p.parse_args()
    try:print(json.dumps(capture(a.root,a.public),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit('original workflow extraction inventory comparison failed')

if __name__=='__main__':main()
