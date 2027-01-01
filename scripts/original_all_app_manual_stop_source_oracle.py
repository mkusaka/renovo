"""Fixed ordinary all-app source rebase/stop label metadata and local conditionals."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, load, require
from original_all_app_closed_history_source_oracle import canonical, checked_history
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_complete_tree_source_oracle import SUPPLIED_SOURCE_SHA, TREE_SHA, capture, read_prior
from original_source_manual_rebase_oracle import CHECK_SCOPE
from original_source_auto_rebase_oracle import SOURCE_FILES
from original_source_internal_checks_oracle import app_table

HISTORY_SHA='716461cd2558a6c37314006cb45cfda03ef1f554e69df2530e3f01e96bf84af2'


def labels(row):
    equal([row['rebase_label'],row['stop_updating_label']],['rebase','stop-updating'])


def checked_labels(observed):
    prior = fixture('branch-history-all-app.reference.json', HISTORY_SHA)
    projects = {}
    for project in (ESLINT,PI):
        source=observed['results'][project]
        cases=[]
        for case,history in zip(source['branch_witness'],prior['projects'][project]['cases'],strict=True):
            equal(case['scenario'],history['scenario']);rows=case.pop('source_manual_labels')
            for row,branch,old in zip(rows,case['branches'],history['rows'],strict=True):
                equal(row['source_branch'],branch['name']);equal(row['source_branch'],old['source_branch']);labels(row)
                for member,expected in zip(row['members'],branch['members'],strict=True):
                    equal(member.pop('identity'),expected);labels(member)
            names=history['represented'];equal(sorted(names),sorted(r['source_branch'] for r in rows if r['source_branch'] in names))
            cases.append(dict(scenario=case['scenario'],source_observation_sha256=history['observation_sha256'],
                source_presentation_sha256=history['presentation_sha256'],rows=rows,represented=names))
        projects[project]=dict(commit=source['commit'],tree=source['tree'],cases=cases)
    # All prior measured branch metadata, source titles, member identities and
    # rosters must remain exact when this observation is removed.
    old=dict(prior);old.pop('ordinary_source_conditional_cases');old.pop('ordinary_source_conditional_cases_sha256')
    equal(checked_history(observed),old)
    equal(sum(len(c['rows']) for p in projects.values()for c in p['cases']),79)
    equal(sum(len(c['represented']) for p in projects.values()for c in p['cases']),38)
    return dict(schema=1,revision=REVISION,tree_fixture_sha256=TREE_SHA,supplied_source_fixture_sha256=SUPPLIED_SOURCE_SHA,
                branch_witness_sha256=SOURCE_SHA,history_sha256=HISTORY_SHA,projects=projects,remote_stage=False)


PROBE = r"""
import {readFileSync} from 'node:fs';
import {stripTypeScriptTypes} from 'node:module';
import {GlobalConfig} from './lib/config/global.ts';
import {logger} from './lib/logger/index.ts';
import platforms from './lib/modules/platform/api.ts';
import {setPlatformApi} from './lib/modules/platform/index.ts';
import {platformScmImpls} from './lib/modules/platform/scm.ts';
import {rebaseCheck} from './lib/workers/repository/update/branch/check-existing.ts';
import {decideBranchReuse} from './lib/workers/repository/update/branch/reuse.ts';
const cases=JSON.parse(readFileSync(process.env.ORIGINAL_MANUAL_STOP_INPUT,'utf8'));
const source=readFileSync('./lib/workers/repository/update/branch/index.ts','utf8');
const a=source.indexOf('      config.stopUpdating = branchPr?.labels?.includes(');
const b=source.indexOf('      // A rebase or retry request is not consent',a);
if(a<0||b<=a)throw Error('fixed ordinary stop source boundary');
const code=stripTypeScriptTypes('function run(config,branchPr,logger){const dependencyDashboardCheck=undefined;\n'+source.slice(a,b)+'\n return null;}',{mode:'transform'});
const run=new Function(code+'\n;return run;')();
class InertScm {}
platformScmImpls.set('local',InertScm);
platforms.set('local',{deleteLabel:async()=>{throw Error('unexpected ordinary label operation');}});
setPlatformApi('local');GlobalConfig.reset();GlobalConfig.set({dryRun:'full'});
const results=[];
for(const c of cases){
 const config={baseBranch:c.target_branch,branchName:c.source_branch,rebaseWhen:'auto',rebaseLabel:c.rebase_label,stopUpdatingLabel:c.stop_updating_label};
 const pr={number:7,title:c.title,labels:c.labels,bodyStruct:{rebaseRequested:c.checkbox}};
 const requested=await rebaseCheck(config,pr);
 const reuse=decideBranchReuse({config:{...config,rebaseRequested:requested},branchPr:pr,branchExists:true,dependencyDashboardCheck:undefined,forceRebase:false});
 // Checked-dashboard/checkbox exceptions are not this ordinary scope.
 const stop=c.checkbox?null:run({...config,rebaseRequested:requested},pr,logger)?.result==='no-work';
 results.push({name:c.name,requested,userRebaseRequested:reuse.userRebaseRequested,reuse:reuse.action,stopped:stop});
}
console.log(JSON.stringify({results}));
"""


def cases(result,history):
    out=[]
    for project,scope in result['projects'].items():
        for point,prior in zip(scope['cases'],history['projects'][project]['cases'],strict=True):
            for row in point['rows']:
                if row['source_branch'] not in point['represented']:continue
                presentation,=[r for r in prior['rows']if r['source_branch']==row['source_branch']]
                title=presentation['pr_title'];rebase=row['rebase_label'];stop=row['stop_updating_label']
                for label,user_title,pr_labels,checkbox,requested,stopped in [
                    ('title','rebase! '+title,[],False,True,False),('label',title,[rebase],False,True,False),
                    ('checkbox',title,[],True,True,None),('none',title,[],False,False,False),
                    ('stop',title,[stop],False,False,True),('manual_stop',title,[rebase,stop],False,True,True),
                ]:
                    out.append(dict(name=f"{project}:{point['scenario']}:{row['source_branch']}:{label}",
                        source_branch=row['source_branch'],target_branch=presentation['base_branch'],title=user_title,
                        rebase_label=rebase,stop_updating_label=stop,labels=pr_labels,checkbox=checkbox,
                        requested=requested,stopped=stopped))
    equal(len(out),228);return out


def comparison(root,expected):
    for file,digest in {**CHECK_SCOPE,**SOURCE_FILES}.items():equal(hashlib.sha256((root/file).read_bytes()).hexdigest(),digest)
    with TemporaryDirectory() as directory:
        path=Path(directory)/'ordinary-manual-stop-input.json';path.write_text(json.dumps(expected))
        proc=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={directory}','--input-type=module','-e',PROBE],cwd=root,
            env={'PATH':os.environ['PATH'],'RENOVATE_X_IGNORE_RE2':'true','LOG_LEVEL':'fatal','ORIGINAL_MANUAL_STOP_INPUT':str(path)},
            capture_output=True,timeout=60)
    if proc.returncode:raise ValueError('fixed ordinary source manual stop failed: '+proc.stderr.decode(errors='replace')[-2000:])
    actual=load(proc.stdout);equal(actual['results'],[dict(name=c['name'],requested=c['requested'],userRebaseRequested=c['requested'],
        reuse='no-reuse' if c['requested'] else 'check-reuse',stopped=c['stopped'])for c in expected]);return len(expected)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','tree-json','public-root','supplied-source-json'):p.add_argument('--'+name,type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();result=checked_labels(capture(a.reference_root,a.tree_json,a.public_root,read_prior(a.supplied_source_json),
        collect_history_all=True,collect_manual_labels=True))
    expected=cases(result,fixture('branch-history-all-app.reference.json',HISTORY_SHA))
    result['ordinary_source_conditional_cases']=comparison(a.reference_root,expected)
    result['ordinary_source_conditional_cases_sha256']=hashlib.sha256(canonical(expected)).hexdigest()
    raw=(json.dumps(result,indent=2,sort_keys=True,ensure_ascii=False)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb') as f:f.write(raw)
    print(json.dumps(dict(sha256=hashlib.sha256(raw).hexdigest(),source_branches=79,represented=38,ordinary_source_conditions=228,external_operations=0)))


if __name__=='__main__':main()
