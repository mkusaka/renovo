"""Exact ordinary dashboard body comparison from fixed source sections.

Only pinned pure source definitions (category/checkbox/deprecation
formatting) are evaluated. The prior measured actual detected dependencies
markdown is independent reference. The whole upstream issue worker and its
nonordinary paths are not called. No provider, real issue, project runtime,
or external checks.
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
from original_source_auto_rebase_oracle import evaluate, HEADS
from original_source_dashboard_metadata_oracle import SOURCE_FILES, RAW_SHA

ROOT=Path(__file__).resolve().parents[1]
SOURCE_SHA="14749012d409b75ac580a1428b2600a7fdd5a38998bbd7980a1fc583093a35fb"
INPUT_SHA="a55088e462cf9743344ac4406781d2704ba3a826ec8bc67ecb896825cf220847"
CLOSED_SHA="222080099b5c9f9f68808f6cceefe0eed5507a9ccfe6843c74846a8f2833a4c3"
DASHBOARD_PATH="lib/workers/repository/dependency-dashboard.ts"


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def checked(path,digest):
    raw=path.read_bytes();equal(sha(raw),digest);return load(raw)


def setup(reference):
    for path,digest in SOURCE_FILES.items():
        equal(sha((reference/path).read_bytes()),digest)
    actual=checked(ROOT/"fixtures/original-complete-tree-source/dashboard-metadata.reference.json",SOURCE_SHA)
    native_inputs=checked(ROOT/"src/reconcile/lifecycle/original_dashboard_data.json",INPUT_SHA)
    equal(native_inputs["actual_metadata_sha256"],SOURCE_SHA)
    original=checked(ROOT/"tests/support/original_complete_tree_cases.json",RAW_SHA)
    closed=checked(ROOT/"src/reconcile/lifecycle/source_closed_history_data.json",CLOSED_SHA) if (ROOT/"src/reconcile/lifecycle/source_closed_history_data.json").is_file() else checked(ROOT/"fixtures/original-complete-tree-source/closed-history-presentations.reference.json",CLOSED_SHA)
    return actual,native_inputs,original,closed


def branch(name,result,pr=None,blocked=None):
    return dict(source_branch=name,result=result,pr_number=pr,blocked_by=blocked)


def cases(actual,native_inputs,original,closed):
    result=[]
    rosters=[
        ("eslint_common",ESLINT,"common_currents",[
            branch("renovate/pin-dependencies","done",7),
            branch("renovate/definitelytyped","done",8),
            branch("renovate/lock-file-maintenance","pending")]),
        ("pi_common",PI,"common_currents",[
            branch("renovate/github-actions-non-major-updates","pending"),
            branch("renovate/pin-dependencies","done",7),
            branch("renovate/lock-file-maintenance","not-scheduled"),
            branch("renovate/jdx-jactionlint-replacement","needs-approval")]),
        ("eslint_historical_closed",ESLINT,"historical_compare_versions_6_1_0",[
            branch("renovate/pin-dependencies","pr-limit-reached"),
            branch("renovate/compare-versions-6.x","already-existed",12),
            branch("renovate/definitelytyped","pr-limit-reached"),
            branch("renovate/lock-file-maintenance","no-work")]),
    ]
    for name,project,scenario,rows in rosters:
        point,=[p for p in native_inputs["points"] if p["project"]==project and p["scenario"]==scenario]
        observed=actual["common"][project] if scenario=="common_currents" else actual["historical"]
        equal([r["source_branch"] for r in rows],[r["source_branch"] for r in point["branches"]])
        require(not observed["source_branch_results_observed"] and not observed["security_section_executed"])
        equal(observed["config"]["osv_summary"],"none")
        equal([observed["dependency_warnings_markdown"],observed["abandoned_markdown"]],["",""])
        p=original["projects"][project];receipt=p["expected_pin_receipt"]
        observed_scope=point["source_observation_sha256"]
        base=point["local_base"]
        group_name=receipt["source_branch"] if scenario=="common_currents" else "renovate/compare-versions-6.x"
        presentation,=[r for r in closed["entries"]if r["local_base"]==base
                        and r["source_observation_sha256"]==observed_scope
                        and r["branch"]==group_name]
        group=presentation["group"]
        request=dict(base=base,complete=True,desired=[group],open=[],created_last_hour=0,
            policy=dict(dependencyDashboard=True,automerge=False,prConcurrentLimit=0,prHourlyLimit=0),
            repository_lifecycle_policy=dict(base=base,config=p["profile"]["config"],config_sha256=receipt["config_sha256"]),
            source_dashboard=dict(project=project,scenario=scenario,base=base,source_observation_sha256=observed_scope,
                complete=True,ordinary_repo_problems_absent=True,ordinary_config_migration_absent=True,branches=rows))
        if scenario=="common_currents":
            pr,=[r["pr_number"] for r in rows if r["source_branch"]==group_name]
            request["open"]=[dict(number=pr,group=group,head=HEADS[project],bot_owned=True,manually_edited=False)]
        else:
            request["source_closed_history"]=dict(base=base,target_branch=presentation["target_branch"],
                source_observation_sha256=observed_scope,source_presentation_sha256=presentation["source_presentation_sha256"],
                complete=True,closed=[dict(number=12,branch=group_name,pr_title=presentation["pr_title"],
                    target_branch=presentation["target_branch"],state="closed",readback="closed",readback_number=12)])
        result.append(dict(name=name,project=project,scenario=scenario,request=request,observed=observed))
    return result


# Extract exact pure original ordinary helper definitions and the section
# call sequence by fixed verified source boundaries. The source issue worker
# itself is not imported/executed; neither are any other source paths.
PROBE=r"""
import {readFileSync} from 'node:fs';
import {stripTypeScriptTypes} from 'node:module';
import {isNonEmptyObject} from '@sindresorhus/is';
import {replacementAlreadyExists} from './lib/workers/repository/common.ts';
import {emojify} from './lib/util/emoji.ts';
import {logger} from './lib/logger/index.ts';
const cases=JSON.parse(readFileSync(0,'utf8'));
const source=readFileSync('./lib/workers/repository/dependency-dashboard.ts','utf8');
function textBetween(start,end){
 const i=source.indexOf(start),j=source.indexOf(end,i+start.length);
 if(i<0||j<=i) throw Error('fixed ordinary source boundary missing '+start);
 return source.slice(i,j);
}
const helpers=[
 textBetween("const approveAllPendingPrs", "function getMarkdownComment"),
 textBetween("function getMarkdownComment", "function isBoxChecked"),
 textBetween("function getCheckbox", "function checkOpenAllRateLimitedPR"),
 textBetween("function formatAsMarkdownLink", "function appendRepoProblems"),
].join('\n');
const first=textBetween("  issueBody += getBranchesListMd(\n    config,\n    branches,\n    (branch) => branch.result === 'needs-approval',",
                        "  const warn = getDepWarningsDashboard");
const rest=textBetween("  const otherRes = [","  // add CVE section");
const depCollect=textBetween("  // Check packageFiles for any deprecations or replacements","  const hasBranches =");
const depRender=textBetween("  if (hasDeprecationsOrReplacements) {","  if (config.dependencyDashboard?.reportAbandonment)");
const compile=(args,body)=>{
 const code=stripTypeScriptTypes('function render('+args+'){\n'+body+'\n}',{mode:'transform'});
 return new Function(code+'\n; return render;')();
};
const ordinaryBranches=compile('config,branches',helpers+'\n let issueBody=""; const hasBranches=branches.length>0;\n'+first+rest+'\n return issueBody;');
const ordinaryDeprecations=compile('packageFiles,isNonEmptyObject,replacementAlreadyExists,emojify,logger',
 helpers+'\n let issueBody="";\n'+depCollect+depRender+'\n return issueBody;');
const result=[];
for(const c of cases){
 const m=c.observed,rows=c.request.source_dashboard.branches;
 const branches=m.branches.map((b,i)=>{
   const r=rows[i];
   if(b.source_branch!==r.source_branch)throw Error('source roster mismatch');
   return {branchName:b.source_branch,baseBranch:b.base_branch,prTitle:b.pr_title,
    dependencyDashboardCategory:b.category,result:r.result,prNo:r.pr_number,
    prBlockedBy:r.blocked_by==='branch_automerge'?'BranchAutomerge':r.blocked_by,
    upgrades:b.members.map(x=>({depName:x.display_name==='undefined'?undefined:x.display_name}))};
 }).filter(b=>b.result!=='automerged');
 const packages={};
 for(const file of m.package_files){
  (packages[file.manager]??=[]).push({packageFile:file.file,deps:file.deps.map(d=>({
   depName:d.name??undefined,packageName:d.package_name??undefined,sourceUrl:d.source_url??undefined,
   deprecationMessage:d.deprecation_message??undefined,updates:d.updates.map(u=>({
    updateType:u.update_type??undefined,newName:u.new_name??undefined,newVersion:u.new_version??undefined
   }))
  }))});
 }
 const config={dependencyDashboard:{groupByBaseBranch:m.config.group_by_base},baseBranches:m.config.base_branches??undefined};
 result.push({name:c.name,
  branch_sections:ordinaryBranches(config,branches),
  deprecations:ordinaryDeprecations(packages,isNonEmptyObject,replacementAlreadyExists,emojify,logger)});
}
console.log(JSON.stringify({result}));
"""


def source_reference(reference,test_cases):
    proc=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],
        cwd=reference,env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"},
        input=json.dumps(test_cases).encode(),capture_output=True,timeout=60)
    if proc.returncode:
        raise ValueError("fixed ordinary source sections failed: "+proc.stderr.decode(errors="replace")[-2000:])
    output=load(proc.stdout)["result"]
    equal([r["name"]for r in output],[r["name"]for r in test_cases])
    rows=[]
    for case,actual in zip(test_cases,output,strict=True):
        obs=case["observed"]
        # Every other ordinary section is independently measured empty or
        # exact pure detected dependency display; no unobserved body section
        # is imported into this finite synthetic ordinary output.
        require(not obs["dependency_warnings_markdown"] and not obs["abandoned_markdown"])
        header=obs["config"]["header"]
        body=(header+"\n\n" if header else "")+actual["deprecations"]+actual["branch_sections"]+obs["detected_dependencies_markdown"]
        equal(obs["config"]["footer"],"")
        rows.append(dict(name=case["name"],request=case["request"],title=obs["config"]["title"],
            source_branch_count=len(obs["branches"]),source_occurrence_count=sum(len(f["deps"])for f in obs["package_files"]),
            ordinary_body=body,ordinary_body_sha256=sha(body.encode())))
    return rows


def native(binary,expected_rows):
    for row in expected_rows:
        req=row["request"]
        report=evaluate(binary,req)
        obs=req["source_dashboard"]
        expected=dict(status="ready_finite_ordinary",source_observation_sha256=obs["source_observation_sha256"],
            source_branch_count=row["source_branch_count"],source_occurrence_count=row["source_occurrence_count"],
            title=row["title"],ordinary_body=row["ordinary_body"],ordinary_body_complete=True,
            full_live_dashboard_complete=False,actual_issue_operation=False)
        equal(report.pop("source_dashboard"),expected)
        legacy=copy.deepcopy(req);legacy.pop("source_dashboard")
        equal(report,evaluate(binary,legacy))
        if "source_closed_history" in req:
            equal(report["dashboard_update"],None)
            equal(report["decisions"][0]["action"],"hold_closed")
    return len(expected_rows)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true")
    p.add_argument("--output",type=Path)
    p.add_argument("--expected",type=Path)
    p.add_argument("--expected-sha")
    p.add_argument("--binary",type=Path)
    a=p.parse_args()
    test_cases=cases(*setup(a.reference_root))
    summary=dict(expected_scopes=len(test_cases),source_reference_cases=0,native_cases=0,
        source_only=not a.source_reference and a.binary is None,external_issue_operations=0,nonordinary_source_execution=False)
    rows=None
    if a.source_reference:
        rows=source_reference(a.reference_root,test_cases)
        summary.update(source_reference_cases=len(rows),bodies=[dict(name=r["name"],sha256=r["ordinary_body_sha256"],bytes=len(r["ordinary_body"].encode()))for r in rows])
        if a.output:
            raw=(json.dumps(dict(schema=1,metadata_sha256=SOURCE_SHA,input_sha256=INPUT_SHA,rows=rows),ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
            with a.output.open("xb") as f:f.write(raw)
            summary["expected_sha256"]=sha(raw)
    if a.expected:
        expected=checked(a.expected,a.expected_sha)
        equal([expected["metadata_sha256"],expected["input_sha256"]],[SOURCE_SHA,INPUT_SHA])
        if rows is not None:equal(rows,expected["rows"])
        rows=expected["rows"]
    if a.binary:
        require(rows is not None)
        summary["native_cases"]=native(a.binary.resolve(),rows)
    print(json.dumps(summary,indent=2))


if __name__=="__main__":
    main()
