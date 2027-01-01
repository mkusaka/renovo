"""Ordinary existing-source stop-updating label review.

Only the exact fixed ordinary source conditional is replayed; no branch
worker, project execution, real label or PR operation, or provider call.
Existing source auto/manual and update intents are independently evaluated
against fixed original desired Groups in a scoped synthetic ledger.
"""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
from best_practices_oracle import ESLINT, PI, equal
from compare import load, require
from original_source_auto_rebase_oracle import evaluate, row, snapshot
from original_source_manual_rebase_oracle import source_profiles, TABLE_SHA, FIXTURE_SHA

ROOT=Path(__file__).resolve().parents[1]
BRANCH_SOURCE="lib/workers/repository/update/branch/index.ts"
BRANCH_SHA="c0fd84f7cadd62b7f707a6079bb25bb4fa4b375d51b7172de9df03efefc9b986"


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def cases(reference):
    equal(sha((reference/BRANCH_SOURCE).read_bytes()),BRANCH_SHA)
    profiles=source_profiles(reference)
    cases=[]
    for project in (ESLINT,PI):
        for name,kind,labels,expected,legacy in [
            ("auto_stop","auto",["stop-updating"],"unchanged","rebase"),
            ("auto_no_stop","auto",[],"rebase","rebase"),
            ("update_stop","update",["stop-updating"],"unchanged","update"),
            ("update_no_stop","update",[],"update","update"),
            ("manual_title_stop","manual_title",["stop-updating"],"unchanged","rebase"),
            ("manual_label_stop","manual_label",["rebase","stop-updating"],"unchanged","rebase"),
        ]:
            cases.append(make(profiles[project],project,name,kind,labels,expected,legacy))
    holds=[]
    for project in (ESLINT,PI):
        holds.append(make(profiles[project],project,"ordinary_dashboard_exception_unobserved","auto",
                    ["stop-updating"],"hold_checks","rebase",exception=True))
    return profiles,cases,holds


def make(profile,project,name,kind,labels,action,legacy,exception=False):
    manual=kind.startswith("manual")
    auto=row("ordinary_stop_original",project,
        "behind-base-branch" if project==PI else "conflicted",
        "source_automerge" if project==PI else "default_conflicted",
        not manual,"rebase" if not manual else "unchanged",
        behind=project==PI and not manual,conflicted=project==ESLINT and not manual)
    req=snapshot(profile,auto)
    check=req["checks"][0]
    if kind=="update":
        # Earlier ordinary bot PR contains only an exact subset of current
        # original group members, so this is an ordinary group update, not a
        # fabricated dependency version or source candidate.
        prior=copy.deepcopy(profile["group"]);require(len(prior["updates"])>1)
        prior["updates"].pop()
        req["open"][0]["group"]=prior
    observed=dict(number=7,head=profile["local_head"],base=profile["local_base"],
        source_observation_sha256=profile["source_observation_sha256"],
        source_presentation_sha256=profile["source_presentation_sha256"],
        target_branch=profile["target_branch"],complete=True,labels=labels,branch_exists=True,
        rebase_checkbox=False,dashboard_request_absent=None if exception else True)
    if manual:
        observed.update(title="rebase! Fixed ordinary update" if kind=="manual_title" else "Fixed ordinary update",
            pr_open=True,target_branch_unchanged=True,internal_checks_satisfied=True,
            schedule_allows_update=True,commit_quota_available=True)
        check["source_manual_rebase"]=observed
    else:
        check["source_stop_updating"]=observed
    status="source_exception_unobserved" if exception else "stop_updating" if "stop-updating" in labels else "not_set"
    expected=dict(status=status,source_stop_requested="stop-updating" in labels,label_operation=False,executable=False)
    return dict(name=project+":"+name,project=project,kind=kind,labels=labels,request=req,expected=expected,
                action=action,legacy_action=legacy,source_stopped="stop-updating" in labels)


PROBE=r"""
import {readFileSync} from 'node:fs';
import {stripTypeScriptTypes} from 'node:module';
import json5 from 'json5';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {logger} from './lib/logger/index.ts';
const input=JSON.parse(readFileSync(0,'utf8'));
const source=readFileSync('./lib/workers/repository/update/branch/index.ts','utf8');
const a=source.indexOf('      config.stopUpdating = branchPr?.labels?.includes(');
const b=source.indexOf('      // A rebase or retry request is not consent',a);
if(a<0||b<=a)throw Error('fixed ordinary stop source boundary');
const original=source.slice(a,b);
const code=stripTypeScriptTypes('function run(config,branchPr,logger){const dependencyDashboardCheck=undefined;\n'+original+'\n return null;}',{mode:'transform'});
const run=new Function(code+'\n;return run;')();
const expanded={},defaults=[];
for(const [name,p] of Object.entries(input.profiles)){
 const {config}=await resolveConfigPresets(json5.parse(p.config));
 const root=mergeChildConfig(getConfig(),config);
 expanded[name]=root;defaults.push({project:name,stopUpdatingLabel:root.stopUpdatingLabel});
}
const results=[];
for(const c of input.cases){
 const config={...expanded[c.project],rebaseRequested:c.kind.startsWith('manual')};
 const pr={number:7,labels:c.labels,bodyStruct:{rebaseRequested:false}};
 const result=run(config,pr,logger);
 results.push({name:c.name,source_stopped:result?.result==='no-work'});
}
console.log(JSON.stringify({defaults,results}));
"""


def reference(reference_root,profiles,actual_cases):
    proc=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],
        cwd=reference_root,env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"},
        input=json.dumps(dict(profiles=profiles,cases=actual_cases)).encode(),capture_output=True,timeout=60)
    if proc.returncode:
        raise ValueError("fixed ordinary stop source condition failed: "+proc.stderr.decode(errors="replace")[-2000:])
    actual=load(proc.stdout)
    equal(actual["defaults"],[dict(project=p,stopUpdatingLabel="stop-updating")for p in profiles])
    equal(actual["results"],[dict(name=c["name"],source_stopped=c["source_stopped"])for c in actual_cases])
    return len(actual_cases)


def native(binary,actual_cases):
    for c in actual_cases:
        req=c["request"];report=evaluate(binary,req);item,=report["decisions"]
        equal(item["action"],c["action"]);equal(item["source_stop_updating"],c["expected"])
        old=copy.deepcopy(req);check=old["checks"][0]
        if c["kind"].startswith("manual"):
            m=check["source_manual_rebase"];m["labels"]=[label for label in m["labels"]if label!="stop-updating"]
        else:
            check.pop("source_stop_updating")
        legacy=evaluate(binary,old);prior,=legacy["decisions"]
        equal(prior["action"],c["legacy_action"]);require("source_stop_updating" not in prior)
        if c["expected"]["status"]=="not_set":
            item.pop("source_stop_updating");equal(report,legacy)
    return len(actual_cases)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true")
    p.add_argument("--binary",type=Path)
    p.add_argument("--freeze",type=Path)
    a=p.parse_args()
    profiles,ordinary,holds=cases(a.reference_root)
    summary=dict(expected_source_cases=len(ordinary),expected_native_ordinary_holds=len(holds),
        source_reference_cases=reference(a.reference_root,profiles,ordinary) if a.source_reference else 0,
        native_cases=native(a.binary.resolve(),ordinary) if a.binary else 0,
        native_ordinary_holds=native(a.binary.resolve(),holds) if a.binary else 0,
        source_only=not a.source_reference and a.binary is None,external_operations=0)
    if a.freeze:
        raw=(json.dumps(dict(schema=1,original_fixture_sha256=FIXTURE_SHA,presentation_table_sha256=TABLE_SHA,
            cases=ordinary,ordinary_holds=holds),ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
        a.freeze.write_bytes(raw);summary["fixture_sha256"]=sha(raw)
    print(json.dumps(summary,indent=2))


if __name__=="__main__":
    main()
