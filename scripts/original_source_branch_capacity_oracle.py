"""Fixed original ordinary branch capacity source limits and local existing-branch count."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, load, require
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_complete_tree_source_oracle import SUPPLIED_SOURCE_SHA,TREE_SHA,capture,read_prior
from original_source_internal_checks_oracle import app_table

SOURCE_FILES={
 'lib/workers/global/limits.ts':'750f019d7048d861f37438bbd4c25250b65641a2867a780ccb7eba4d2eabfc0b',
 'lib/workers/repository/process/limits.ts':'884931a1aee02b0878a9384021718d8d21eb7d71360070db50fe087bf8e329f8',
 'lib/workers/repository/update/branch/index.ts':'c0fd84f7cadd62b7f707a6079bb25bb4fa4b375d51b7172de9df03efefc9b986'}


def canonical(value):return json.dumps(value,sort_keys=True,separators=(',',':'),ensure_ascii=False).encode()


def fold(values):
    require(values and all(type(v)is int and 0<=v<2**32 for v in values));return 0 if 0 in values else min(values)


def checked_limits(observed):
    app=app_table();projects={}
    for project in (ESLINT,PI):
        scope,=[s for s in app['scopes']if s['project']==project];source=observed['results'][project];cases=[]
        for case,point in zip(source['branch_witness'],scope['scenarios'],strict=True):
            equal(case['scenario'],point['scenario']);rows=case.pop('source_branch_limits')
            for row,branch in zip(rows,case['branches'],strict=True):
                equal(row['source_branch'],branch['name'])
                for member,expected in zip(row['members'],branch['members'],strict=True):
                    equal(member.pop('identity'),expected);member['dep_name']=expected['name']
                    require(type(member['branch_limit_present'])is bool)
                    require(member['branch_concurrent_limit']is None or type(member['branch_concurrent_limit'])is int)
                values=row['members']
                equal(row['ordinary_branch_limit'],fold([v['branch_concurrent_limit']if v['branch_concurrent_limit']is not None else v['pr_concurrent_limit'] for v in values]))
                equal(row['ordinary_pr_concurrent_limit'],fold([v['pr_concurrent_limit']for v in values]))
                equal(row['ordinary_pr_hourly_limit'],fold([v['pr_hourly_limit']for v in values]))
            equal([r['source_branch']for r in rows],point['source_roster_order'])
            known={g['group']['name']for g in point['groups']}
            cases.append(dict(scenario=point['scenario'],source_observation_sha256=point['observation_sha256'],rows=rows,represented=[r['source_branch']for r in rows if r['source_branch']in known]))
        projects[project]=dict(commit=source['commit'],tree=source['tree'],cases=cases)
    equal(observed,fixture('branch-witness.reference.json',SOURCE_SHA));equal(sum(len(c['rows'])for p in projects.values()for c in p['cases']),79)
    equal(sum(len(c['represented'])for p in projects.values()for c in p['cases']),38)
    return dict(schema=1,revision=REVISION,tree_fixture_sha256=TREE_SHA,supplied_source_fixture_sha256=SUPPLIED_SOURCE_SHA,
                branch_witness_sha256=SOURCE_SHA,projects=projects,actual_branch_operations=0)


def ledgers(source):
    out=[]
    for project,scope in source['projects'].items():
        for point in scope['cases']:
            rows=point['rows'];names=[r['source_branch']for r in rows];limits=sorted({r['ordinary_branch_limit']for r in rows if 0<r['ordinary_branch_limit']<len(names)})
            observations=[('none',[]),('all',names)]
            for limit in limits:
                observations.extend([(f'before_limit_{limit}',names[:limit-1]),(f'at_limit_{limit}',names[:limit]),
                    (f'above_limit_{limit}',names[:limit+1])])
                # At the same count, the first represented source branch is
                # absent but other ordinary existing branches remain.
                first=point['represented'][0]
                observations.append((f'at_limit_existing_subset_{limit}',[n for n in names if n!=first][:limit]))
            for label,existing in observations:
                # Complete fixed source planned roster, including unrepresented
                # source rows. These are inert existing-branch observations.
                out.append(dict(name=f"{project}:{point['scenario']}:{label}",project=project,scenario=point['scenario'],
                    existing=existing,rows=rows,source_observation_sha256=point['source_observation_sha256']))
    return out


PROBE=r"""
import {readFileSync} from 'node:fs';
import platforms from './lib/modules/platform/api.ts';
import {setPlatformApi} from './lib/modules/platform/index.ts';
import {platformScmImpls} from './lib/modules/platform/scm.ts';
import {getConcurrentBranchesCount} from './lib/workers/repository/process/limits.ts';
import {calcLimit, isLimitReached, setCount} from './lib/workers/global/limits.ts';
const cases=JSON.parse(readFileSync(process.env.ORIGINAL_BRANCH_CAPACITY_INPUT,'utf8'));
const results=[];
for(const c of cases){
 const known=new Set(c.rows.map(r=>r.source_branch));const existing=new Set(c.existing);let observed=[];
 class InertScm { async branchExists(name){if(!known.has(name))throw Error('outside fixed ordinary branch roster');observed.push(name);return existing.has(name);} }
 platformScmImpls.set('local',InertScm);platforms.set('local',{});setPlatformApi('local');
 const branches=c.rows.map(r=>({branchName:r.source_branch,isVulnerabilityAlert:false,upgrades:r.members.map(m=>({
   depName:m.dep_name??undefined,branchConcurrentLimit:m.branch_limit_present?m.branch_concurrent_limit:undefined,
   prConcurrentLimit:m.pr_concurrent_limit,prHourlyLimit:m.pr_hourly_limit}))}));
 const count=await getConcurrentBranchesCount(branches);setCount('Branches',count);setCount('HourlyPRs',0);
 const decisions=branches.map(b=>({source_branch:b.branchName,existing:existing.has(b.branchName),
   branch_limit:calcLimit(b.upgrades,'branchConcurrentLimit'),hold:!existing.has(b.branchName)&&isLimitReached('Branches',b)}));
 results.push({name:c.name,count,observed,decisions});
}
console.log(JSON.stringify({results}));
"""


def source_conditions(reference,values):
    with TemporaryDirectory()as d:
        path=Path(d)/'ordinary-branch-capacity.json';path.write_text(json.dumps(values))
        proc=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={d}','--input-type=module','-e',PROBE],cwd=reference,
            env={'PATH':os.environ['PATH'],'RENOVATE_X_IGNORE_RE2':'true','LOG_LEVEL':'fatal','ORIGINAL_BRANCH_CAPACITY_INPUT':str(path)},capture_output=True,timeout=60)
    if proc.returncode:raise ValueError('ordinary source capacity comparison failed: '+proc.stderr.decode(errors='replace')[-2000:])
    got=load(proc.stdout)['results'];expected=[]
    for c in values:
        count=len(c['existing']);existing=set(c['existing']);decisions=[]
        for r in c['rows']:
            limit=r['ordinary_branch_limit'];there=r['source_branch']in existing
            decisions.append(dict(source_branch=r['source_branch'],existing=there,branch_limit=limit,hold=not there and limit>0 and count>=limit))
        expected.append(dict(name=c['name'],count=count,observed=[r['source_branch']for r in c['rows']],decisions=decisions))
    equal(got,expected);return got


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','tree-json','public-root','supplied-source-json'):p.add_argument('--'+name,type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args()
    for name,digest in SOURCE_FILES.items():equal(hashlib.sha256((a.reference_root/name).read_bytes()).hexdigest(),digest)
    result=checked_limits(capture(a.reference_root,a.tree_json,a.public_root,read_prior(a.supplied_source_json),collect_branch_limits=True))
    values=ledgers(result);result['ordinary_source_conditions']=source_conditions(a.reference_root,values)
    result['ordinary_source_conditions_sha256']=hashlib.sha256(canonical(values)).hexdigest()
    raw=(json.dumps(result,indent=2,sort_keys=True,ensure_ascii=False)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb')as f:f.write(raw)
    print(json.dumps(dict(sha256=hashlib.sha256(raw).hexdigest(),source_branches=79,represented=38,
        source_conditions=len(values),source_gate_rows=sum(len(c['rows'])for c in values),external_branch_operations=0)))

if __name__=='__main__':main()
