"""Ordinary closed source history positives from actual fixed presentation.

Exact source branch/title/base/recreate facts and source Group scope, fixed
mock platform lookups only for optional pinned reference. Native runs a
scoped synthetic complete-history intent ledger, not real PR creation or
reopen. No source project runtime or external network/provider.
"""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
from best_practices_oracle import equal
from compare import load, require

ROOT = Path(__file__).resolve().parents[1]
RAW_SHA = "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
SOURCE_FILES = {
    "lib/workers/repository/update/branch/check-existing.ts": "ab204e4e167ae9e227f3f60c9e38f25a4969a9a61cb7c5039aa5053fc9a85684",
    "lib/workers/repository/update/branch/check-existing.spec.ts": "90abce5b0d2d56c170d222bb349a319a00f0e725774f4fc44a3173ddfadfd526",
    "lib/workers/repository/updates/generate.ts": "580b32586ef90c16dbe94a7f2d0d89b066ea745534c0d28efe2d947e5d4d356c",
}


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def row(entry, number=12, readback="closed"):
    return dict(number=number,branch=entry["branch"],pr_title=entry["pr_title"],
                target_branch=entry["target_branch"],state="closed",readback=readback,
                readback_number=None if readback=="missing" else number)


def cases_for(entry, source_rows):
    presentation, = [
        r["branch_history"] for r in source_rows
        if r["source_observation_sha256"]==entry["source_observation_sha256"]
        and r["metadata_sha256"]==entry["source_presentation_sha256"]
        and r["branch_history"]["source_branch"]==entry["branch"]
    ]
    equal([presentation["pr_title"],presentation["base_branch"],presentation["recreate_closed"]],
          [entry["pr_title"],entry["target_branch"],entry["recreate_closed"]])
    rows=[]
    def add(name, history, match=None, missing=False):
        recreate=entry["recreate_closed"]
        status=("source_recreation_allowed" if recreate else
                "matching_pr_missing" if missing else
                "matching_closed_pr" if match else "no_matching_closed_pr")
        found=match if not recreate and not missing else None
        rows.append(dict(name=entry["source_observation_sha256"][:8]+":"+entry["branch"]+":"+name,
                         entry=entry,presentation=presentation,history=history,source_found=found,
                         lookup_calls=0 if recreate else 1,
                         readback_calls=1 if match and not recreate else 0,
                         expected_status=status,expected_number=match if not recreate else None,
                         action="hold_closed" if found else "create"))
    add("complete_no_match",[])
    add("matching_closed",[row(entry)],12)
    if not entry["recreate_closed"]:
        add("verified_missing_readback",[row(entry,readback="missing")],12,True)
    # Existing common-current source includes distinct branches with the same
    # title. Use only an actually observed other branch in the same source
    # scope as an ordinary same-title history case.
    other=next((r["branch_history"] for r in source_rows
                if r["source_observation_sha256"]==entry["source_observation_sha256"]
                and r["metadata_sha256"]==entry["source_presentation_sha256"]
                and r["branch_history"]["source_branch"]!=entry["branch"]
                and r["branch_history"]["base_branch"]==entry["target_branch"]
                and r["branch_history"]["pr_title"]==entry["pr_title"]),None)
    if other:
        add("same_title_other_branch",[row(entry)|{"branch":other["source_branch"]}])
    return rows


def expectation(reference, table_path, table_sha):
    for path,digest in SOURCE_FILES.items():
        equal(sha((reference/path).read_bytes()),digest)
    raw=table_path.read_bytes();equal(sha(raw),table_sha)
    table=load(raw)
    frozen_raw=(ROOT/"tests/support/original_complete_tree_cases.json").read_bytes()
    equal(sha(frozen_raw),RAW_SHA)
    frozen=load(frozen_raw)
    configs={}
    for project,profile in frozen["projects"].items():
        receipt=profile["expected_pin_receipt"]
        config=profile["profile"]["config"]
        equal(sha(config.encode()),receipt["config_sha256"])
        configs[receipt["local_base"]]=dict(config=config,config_sha256=receipt["config_sha256"])
    cases=[]
    for entry in table["entries"]:
        require(entry["local_base"] in configs)
        cases.extend(cases_for(entry,table["source_rows"]))
    return configs,cases


PROBE = """
import {readFileSync} from 'node:fs';
import platforms from './lib/modules/platform/api.ts';
import {setPlatformApi} from './lib/modules/platform/index.ts';
import {platformScmImpls} from './lib/modules/platform/scm.ts';
import {prAlreadyExisted} from './lib/workers/repository/update/branch/check-existing.ts';
const cases=JSON.parse(readFileSync(0,'utf8'));
const results=[];
for(const c of cases){
 const src=c.presentation;
 let lookups=0,readbacks=0;
 class NoScm { }
 platformScmImpls.set('local',NoScm);
 platforms.set('local',{
   findPr:async(q)=>{
     lookups++;
     if(q.state!=='!open')throw Error('unexpected ordinary source lookup');
     const match=c.history.find(h=>h.branch===q.branchName&&h.pr_title===q.prTitle&&h.target_branch===q.targetBranch);
     return match?{number:match.number}:null;
   },
   getPr:async(n)=>{
     readbacks++;
     const h=c.history.find(h=>h.number===n);
     if(!h)throw Error('unexpected ordinary source readback');
     return h.readback==='missing'?null:{number:n,state:h.readback};
   }
 });
 setPlatformApi('local');
 const got=await prAlreadyExisted({
   branchName:src.source_branch,baseBranch:src.base_branch,prTitle:src.pr_title,
   branchPrefix:src.branch_prefix,branchPrefixOld:src.branch_prefix_old,
   recreateClosed:src.recreate_closed
 });
 results.push({name:c.name,found:got?.number??null,lookup_calls:lookups,readback_calls:readbacks});
}
console.log(JSON.stringify({results}));
"""


def source_reference(reference,cases):
    proc=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],
        cwd=reference,env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"},
        input=json.dumps(cases).encode(),capture_output=True,timeout=60)
    if proc.returncode:
        raise ValueError("ordinary source closed history failed: "+proc.stderr.decode(errors="replace")[:2000])
    report=load(proc.stdout)
    equal(sorted(report),["results"])
    equal(report["results"],[dict(name=c["name"],found=c["source_found"],
          lookup_calls=c["lookup_calls"],readback_calls=c["readback_calls"]) for c in cases])
    return len(cases)


def snapshot(configs,case):
    e=case["entry"];base=e["local_base"]
    return dict(base=base,complete=True,desired=[e["group"]],open=[],
        policy=dict(dependencyDashboard=True,automerge=False,prConcurrentLimit=0,prHourlyLimit=0),
        repository_lifecycle_policy=dict(base=base,**configs[base]),
        created_last_hour=0,
        source_closed_history=dict(base=base,target_branch=e["target_branch"],
            source_observation_sha256=e["source_observation_sha256"],
            source_presentation_sha256=e["source_presentation_sha256"],complete=True,closed=case["history"]))


def evaluate(binary,q):
    proc=subprocess.run([str(binary),"lifecycle"],input=json.dumps(q).encode(),env={},
                        capture_output=True,check=True,timeout=20)
    require(not proc.stderr)
    return load(proc.stdout)


def native(binary,configs,cases):
    for case in cases:
        e=case["entry"];req=snapshot(configs,case)
        report=evaluate(binary,req);item,=report["decisions"]
        equal([item["group"],item["action"],item["number"],item["expected_head"]],
              [e["group"]["name"],case["action"],None,None])
        equal(item["source_closed_history"],dict(status=case["expected_status"],
            source_observation_sha256=e["source_observation_sha256"],
            source_presentation_sha256=e["source_presentation_sha256"],
            source_branch=e["branch"],target_branch=e["target_branch"],pr_title=e["pr_title"],
            recreate_closed=e["recreate_closed"],matched_closed_number=case["expected_number"]))
        if case["action"]=="hold_closed":
            equal(report["dashboard_update"],None)
        legacy=copy.deepcopy(req);legacy.pop("source_closed_history")
        old=evaluate(binary,legacy);prior,=old["decisions"]
        equal(prior["action"],"create")
        require("source_closed_history" not in prior)
        if case["action"]=="create":
            item.pop("source_closed_history")
            equal(report,old)
    return len(cases)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--table",type=Path,required=True)
    p.add_argument("--table-sha",required=True)
    p.add_argument("--source-reference",action="store_true")
    p.add_argument("--binary",type=Path)
    a=p.parse_args()
    configs,cases=expectation(a.reference_root,a.table,a.table_sha)
    print(json.dumps(dict(expected_cases=len(cases),source_reference_cases=source_reference(a.reference_root,cases) if a.source_reference else 0,
        native_cases=native(a.binary.resolve(),configs,cases) if a.binary else 0,
        source_only=not a.source_reference and a.binary is None,scoped_synthetic_ledger=True,actual_remote_operations=0,
        statuses=[dict(name=c["name"],action=c["action"],source_status=c["expected_status"])for c in cases]),indent=2))


if __name__=="__main__":
    main()
