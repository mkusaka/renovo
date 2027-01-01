"""Ordinary source manual rebase request + ready existing-branch intent.

Fixed original source functions only, dryRun full and in-memory mocks.
No actual label deletion, branch operation, real PR, source project or network.
The native existing ledger remains a separate synthetic ordinary scope.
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
from original_source_auto_rebase_oracle import (
    FIXTURE_SHA, ROOT, evaluate, source_inputs, snapshot, row,
)

TABLE_SHA = "222080099b5c9f9f68808f6cceefe0eed5507a9ccfe6843c74846a8f2833a4c3"
CHECK_SCOPE = {
    "lib/workers/repository/update/branch/check-existing.ts": "ab204e4e167ae9e227f3f60c9e38f25a4969a9a61cb7c5039aa5053fc9a85684",
    "lib/workers/repository/update/branch/check-existing.spec.ts": "90abce5b0d2d56c170d222bb349a319a00f0e725774f4fc44a3173ddfadfd526",
    "lib/workers/repository/update/branch/index.ts": "c0fd84f7cadd62b7f707a6079bb25bb4fa4b375d51b7172de9df03efefc9b986",
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def source_profiles(reference):
    for path, digest in CHECK_SCOPE.items():
        equal(sha((reference/path).read_bytes()), digest)
    profiles = source_inputs(reference)
    raw = (ROOT/"tests/support/original_complete_tree_cases.json").read_bytes()
    equal(sha(raw), FIXTURE_SHA)
    fixture = load(raw)
    table = (ROOT/"fixtures/original-complete-tree-source/closed-history-presentations.reference.json").read_bytes()
    equal(sha(table), TABLE_SHA)
    entries = load(table)["entries"]
    for project, profile in profiles.items():
        actual = fixture["projects"][project]
        rules = json.loads(actual["profile"]["rules"])
        require(not any("rebaseLabel" in rule or "stopUpdatingLabel" in rule for rule in rules))
        receipt = actual["expected_pin_receipt"]
        source, = [e for e in entries if e["local_base"]==profile["local_base"]
            and e["group"]==profile["group"]
            and e["source_observation_sha256"]==receipt["source_observation_sha256"]]
        profile["source_observation_sha256"] = source["source_observation_sha256"]
        profile["source_presentation_sha256"] = source["source_presentation_sha256"]
        profile["target_branch"] = source["target_branch"]
    return profiles


def cases():
    result = []
    for project in (ESLINT, PI):
        for name, title, labels, checkbox, expected in [
            ("title", "rebase! Fixed ordinary update", [], False, "title"),
            ("label", "Fixed ordinary update", ["rebase"], False, "label"),
            ("checkbox", "Fixed ordinary update", [], True, "checkbox"),
            ("title_precedes_label_checkbox", "rebase! Fixed ordinary update", ["rebase"], True, "title"),
            ("label_precedes_checkbox", "Fixed ordinary update", ["rebase"], True, "label"),
            ("no_request", "Fixed ordinary update", [], False, "none"),
        ]:
            requested=expected!="none"
            result.append(dict(project=project,name=project+":"+name,title=title,labels=labels,
                checkbox=checkbox,signal=expected,source_user_rebase_requested=requested,
                status="ready" if requested else "no_request",action="rebase" if requested else "unchanged"))
    return result


def ordinary_holds():
    """Existing normal operations whose readiness is not yet present.
    They are not extra upstream rebaseCheck comparisons: upstream has a
    broader branch worker, while this native ordinary scope preserves holds.
    """
    result=[]
    for project in (ESLINT, PI):
        for name, status, action in [
            ("already_pending", "pending_or_modified", "unchanged"),
            ("modified_branch", "pending_or_modified", "unchanged"),
            ("waiting_internal_checks", "preconditions_held", "hold_checks"),
            ("outside_schedule", "preconditions_held", "hold_checks"),
        ]:
            result.append(dict(project=project,name=project+":"+name,ordinary_state=name,
                title="Fixed ordinary update",labels=["rebase"],checkbox=False,signal="label",
                source_user_rebase_requested=True,status=status,action=action))
    return result


PROBE = """
import {readFileSync} from 'node:fs';
import json5 from 'json5';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import platforms from './lib/modules/platform/api.ts';
import {setPlatformApi} from './lib/modules/platform/index.ts';
import {platformScmImpls} from './lib/modules/platform/scm.ts';
import {rebaseCheck} from './lib/workers/repository/update/branch/check-existing.ts';
import {decideBranchReuse} from './lib/workers/repository/update/branch/reuse.ts';
const {profiles,cases}=JSON.parse(readFileSync(0,'utf8'));
const expanded={};
const defaults=[];
for(const [name,p] of Object.entries(profiles)){
 const {config}=await resolveConfigPresets(json5.parse(p.config));
 const root=mergeChildConfig(getConfig(),config);
 expanded[name]=root;
 defaults.push({project:name,rebaseLabel:root.rebaseLabel,stopUpdatingLabel:root.stopUpdatingLabel});
}
const results=[];
for(const c of cases){
 let deleted=0;
 class InertScm {}
 platformScmImpls.set('local',InertScm);
 platforms.set('local',{deleteLabel:async()=>{deleted++;throw Error('unexpected label operation in full dry run');}});
 setPlatformApi('local');
 GlobalConfig.reset();
 GlobalConfig.set({dryRun:'full'});
 const p=profiles[c.project],root=expanded[c.project];
 const pr={number:7,title:c.title,labels:c.labels,bodyStruct:{rebaseRequested:c.checkbox}};
 const config={...root,baseBranch:p.target_branch,branchName:p.group.name,rebaseWhen:'auto'};
 const requested=await rebaseCheck(config,pr);
 const reuse=decideBranchReuse({config:{...config,rebaseRequested:requested},branchPr:pr,
     branchExists:true,dependencyDashboardCheck:undefined,forceRebase:false});
 results.push({name:c.name,requested,action:reuse.action,userRebaseRequested:reuse.userRebaseRequested,deleted});
}
console.log(JSON.stringify({defaults,results}));
"""


def reference(reference_root, profiles, test_cases):
    proc=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],
        cwd=reference_root,env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"},
        input=json.dumps(dict(profiles=profiles,cases=test_cases)).encode(),capture_output=True,timeout=60)
    if proc.returncode:
        raise ValueError("ordinary fixed manual source failed: "+proc.stderr.decode(errors="replace")[:2000])
    actual=load(proc.stdout)
    equal(actual["defaults"],[dict(project=p,rebaseLabel="rebase",stopUpdatingLabel="stop-updating") for p in profiles])
    equal(actual["results"],[dict(name=c["name"],requested=c["source_user_rebase_requested"],
        action="no-reuse" if c["source_user_rebase_requested"] else "check-reuse",
        userRebaseRequested=c["source_user_rebase_requested"],deleted=0) for c in test_cases])
    return len(test_cases)


def native_snapshot(profile, case):
    p=case["project"]
    auto=row("ordinary_unmodified_current",p,
             "behind-base-branch" if p==PI else "conflicted",
             "source_automerge" if p==PI else "default_conflicted",False,"unchanged",behind=False)
    req=snapshot(profile,auto)
    req["checks"][0]["source_manual_rebase"]=dict(
        number=7,head=profile["local_head"],base=profile["local_base"],
        source_observation_sha256=profile["source_observation_sha256"],
        source_presentation_sha256=profile["source_presentation_sha256"],
        target_branch=profile["target_branch"],complete=True,title=case["title"],labels=case["labels"],
        rebase_checkbox=case["checkbox"],branch_exists=True,pr_open=True,target_branch_unchanged=True,
        internal_checks_satisfied=True,schedule_allows_update=True,commit_quota_available=True)
    state=case.get("ordinary_state")
    check=req["checks"][0]
    if state=="already_pending":
        check["rebase_pending"]=True
    elif state=="modified_branch":
        check["source_auto_rebase"]["branch_modified"]=True
    elif state=="waiting_internal_checks":
        check["source_manual_rebase"]["internal_checks_satisfied"]=False
    elif state=="outside_schedule":
        check["source_manual_rebase"]["schedule_allows_update"]=False
    return req


def native(binary, profiles, test_cases):
    for case in test_cases:
        profile=profiles[case["project"]]
        req=native_snapshot(profile,case)
        got=evaluate(binary,req)
        item,=got["decisions"]
        equal([item["group"],item["expected_head"],item["number"],item["action"]],
              [profile["group"]["name"],profile["local_head"],7,case["action"]])
        equal(item["source_manual_rebase"],dict(status=case["status"],signal=case["signal"],
            source_user_rebase_requested=case["source_user_rebase_requested"],label_removed=False,executable=False))
        old=copy.deepcopy(req);old["checks"][0].pop("source_manual_rebase")
        baseline=evaluate(binary,old);prior,=baseline["decisions"]
        equal(prior["action"],"unchanged")
        require("source_manual_rebase" not in prior)
        if case["action"]=="unchanged":
            item.pop("source_manual_rebase");equal(got,baseline)
    return len(test_cases)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true")
    p.add_argument("--binary",type=Path)
    p.add_argument("--freeze",type=Path)
    a=p.parse_args()
    profiles=source_profiles(a.reference_root);test_cases=cases();held=ordinary_holds()
    frozen=dict(schema=1,original_fixture_sha256=FIXTURE_SHA,presentation_table_sha256=TABLE_SHA,
        scope={project:{k:p[k] for k in ("local_base","local_head","source_observation_sha256","source_presentation_sha256","target_branch")}
               for project,p in profiles.items()},cases=test_cases,ordinary_holds=held)
    if a.freeze:
        raw=(json.dumps(frozen,ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
        a.freeze.write_bytes(raw)
        print("ordinary frozen cases SHA256 "+sha(raw))
    print(json.dumps(dict(expected_cases=len(test_cases),
        source_reference_cases=reference(a.reference_root,profiles,test_cases) if a.source_reference else 0,
        native_cases=native(a.binary.resolve(),profiles,test_cases) if a.binary else 0,
        expected_native_ordinary_holds=len(held),
        native_ordinary_holds=native(a.binary.resolve(),profiles,held) if a.binary else 0,
        source_only=not a.source_reference and a.binary is None,actual_remote_operations=0,label_operations=0),indent=2))


if __name__=="__main__":
    main()
