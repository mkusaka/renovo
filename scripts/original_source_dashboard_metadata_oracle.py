"""Observe ordinary dashboard metadata on complete fixed original rosters.

Only upstream extraction/branchify with existing frozen response catalogs
and its pure detected-dependencies/ordinary warning display helpers. No
dashboard issue ensure/read, provider write, security checks, source project
runtime, artifact worker, or real registry. All branch operation states
remain separately supplied ordinary synthetic observations.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, load, require
import original_complete_tree_source_oracle as common
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_eslint_historical_branch_history_oracle import (
    HISTORICAL_SHA, OBSERVATION_SHA, SCENARIO, expected as historical_expected,
)
from original_pi_lifecycle_operations import SOURCE_SHA as PRIOR_SOURCE_SHA

ROOT=Path(__file__).resolve().parents[1]
RAW_SHA="4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
COMMON_HISTORY_SHA="8531bd832678600292d5b36b7e440979406d90b0b50a144294997926dfc0d5ac"
HISTORICAL_HISTORY_SHA="ed48f207d95af8201f8cb5849bf9777d5b651c59deec408a738d321729697dc3"
SOURCE_FILES={
    "lib/workers/repository/dependency-dashboard.ts":"533283a8ffca66c031d9ca623c3dd355b3072852c2a1178611b2dc1bbfac3a92",
    "lib/workers/repository/dependency-dashboard.spec.ts":"132092a3cd86198888ca3e959d6df6730fcdaa3d6588703f32239466b627ab62",
    "lib/workers/repository/package-files.ts":"054bf1cd2e08b39232f8738566b46558a49c8bfd19f3f27c054ef1c0e1576be1",
    "lib/workers/repository/errors-warnings.ts":"7cdf0a263255ec4b77b58f9426dea485cebf2d3e8753c75e34baf162b77c79b7",
    "lib/workers/repository/__fixtures__/dependency-dashboard-with-2-PR-closed-ignored.txt":"a9b880de8829d6ac9fbd56cd41f413ca4c6a30bc47e8264c9ff4554a77666cda",
}


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def checked(path,digest):
    raw=path.read_bytes()
    equal(sha(raw),digest)
    return load(raw)


MARKER="   if(input.collectArtifacts){report.source_literal_artifact_witness=[];"
INSERTION="""
   if(scenario.name==='common_currents'||scenario.name==='historical_compare_versions_6_1_0'){
    const {PackageFiles}=await import('./lib/workers/repository/package-files.ts');
    const {getDepWarningsDashboard}=await import('./lib/workers/repository/errors-warnings.ts');
    const {getAbandonedPackagesMd}=await import('./lib/workers/repository/dependency-dashboard.ts');
    const template=await import('./lib/util/template/index.ts');
    const cfg=full.dependencyDashboard??{};
    const branches=planned.branches.map(b=>({
      source_branch:b.branchName,base_branch:b.baseBranch??null,pr_title:b.prTitle,
      category:b.dependencyDashboardCategory??null,
      members:b.upgrades.map(u=>({identity:update(u),display_name:String(u.depName)}))
    }));
    const package_files=[];
    for(const [manager,rows] of Object.entries(packages)) for(const p of rows)
     package_files.push({manager,file:p.packageFile,deps:p.deps.map(d=>({
       display_name:String(d.depName),name:d.depName??null,package_name:d.packageName??null,
       current_value:d.currentValue??null,current_digest:d.currentDigest??null,locked:d.lockedVersion??null,
       skip_reason:d.skipReason??null,source_url:d.sourceUrl??null,
       deprecation_message:d.deprecationMessage??null,is_abandoned:d.isAbandoned??false,
       most_recent_timestamp:d.mostRecentTimestamp??null,
       updates:(d.updates??[]).map(u=>({new_value:u.newValue??null,new_version:u.newVersion??null,
         new_name:u.newName??null,new_package_name:u.newPackageName??null,
         update_type:u.updateType??null,lockfile_update:u.isLockfileUpdate??false}))
     }))});
    // Pure ordinary display: the same post-fetch snapshot and complete
    // base branch used by the fixed source repository pipeline.
    PackageFiles.clear();
    PackageFiles.add(full.baseBranch,structuredClone(packages));
    const detected=PackageFiles.getDashboardMarkdown(Number.MAX_SAFE_INTEGER);
    const warnings=getDepWarningsDashboard(packages,full);
    const abandoned=cfg.reportAbandonment?getAbandonedPackagesMd(full,packages):'';
    report.source_dashboard_metadata={
      source_branch_results_observed:false,branches,package_files,
      config:{enabled:cfg.enabled??false,title:cfg.title??'Dependency Dashboard',
       root_approval:full.dependencyDashboardApproval??false,
       autoclose:cfg.autoclose??false,group_by_base:cfg.groupByBaseBranch??false,
       base_branches:full.baseBranches??null,base_branch:full.baseBranch,
       report_abandonment:cfg.reportAbandonment??false,
       header_raw:cfg.header??null,footer_raw:cfg.footer??null,
       header:cfg.header?.length?template.compile(cfg.header,full):'',
       footer:cfg.footer?.length?template.compile(cfg.footer,full):'',
       osv_summary:cfg.osvVulnerabilitySummary??null},
      detected_dependencies_markdown:detected,
      dependency_warnings_markdown:warnings,abandoned_markdown:abandoned,
      full_dashboard_body_observed:false,security_section_executed:false,external_issue_operations:0
    };
   }
"""


def probe():
    require(common.PROBE.count(MARKER)==1)
    return common.PROBE.replace(MARKER,INSERTION+MARKER)


def source_inputs(reference,tree,public,prior_path):
    common.verify(reference)
    for path,digest in SOURCE_FILES.items():
        equal(sha((reference/path).read_bytes()),digest)
    history=checked(ROOT/"fixtures/original-complete-tree-source/branch-history.reference.json",COMMON_HISTORY_SHA)
    old_history=checked(ROOT/"fixtures/original-complete-tree-source/historical-eslint-compare-versions-branch-history.reference.json",HISTORICAL_HISTORY_SHA)
    fixed=checked(ROOT/"tests/support/original_complete_tree_cases.json",RAW_SHA)
    source=fixture("branch-witness.reference.json",SOURCE_SHA)
    equal(SOURCE_SHA,PRIOR_SOURCE_SHA)
    common.read_prior(prior_path)
    historical=historical_expected(tree,public)
    equal(len(historical[-1]["source_report"]["branches"]),4)
    equal(sum(len(v["branches"])for v in history["projects"].values()),7)
    return history,old_history,fixed,source,historical


def validate_metadata(metadata, source_report, expected_history=None):
    require(not metadata["source_branch_results_observed"])
    require(not metadata["full_dashboard_body_observed"])
    require(not metadata["security_section_executed"])
    equal(metadata["external_issue_operations"],0)
    equal(len(metadata["branches"]),len(source_report["branches"]))
    for index,(row,branch) in enumerate(zip(metadata["branches"],source_report["branches"],strict=True)):
        equal(row["source_branch"],branch["name"])
        equal([m.pop("identity") for m in row["members"]],branch["members"])
        require(isinstance(row["pr_title"],str) and bool(row["pr_title"]))
        require(row["category"] is None or isinstance(row["category"],str))
        if expected_history is not None:
            old=expected_history[index]
            equal([row["source_branch"],row["pr_title"],row["base_branch"]],
                  [old["source_branch"],old["pr_title"],old["base_branch"]])
    require(metadata["detected_dependencies_markdown"].startswith("## Detected Dependencies\n\n"))
    return metadata


def actual_common(reference,tree,public,prior_path,history,source):
    old_probe=common.PROBE
    common.PROBE=probe()
    try:
        actual=common.capture(reference,tree,public,common.read_prior(prior_path))
    finally:
        common.PROBE=old_probe
    result={}
    for project in (ESLINT,PI):
        data=actual["results"][project]
        expected=source["results"][project]
        equal([data["commit"],data["tree"],data["inventory"]],[expected["commit"],expected["tree"],expected["inventory"]])
        report,=[r for r in data["branch_witness"] if r["scenario"]=="common_currents"]
        metadata=report.pop("source_dashboard_metadata")
        old,=[r for r in expected["branch_witness"] if r["scenario"]=="common_currents"]
        equal(report,old)
        result[project]=validate_metadata(metadata,old,history["projects"][project]["branches"])
        equal(sum(len(f["deps"])for f in metadata["package_files"]),len(data["inventory"]))
    return result


def actual_historical(reference,historical,old_history):
    source,rows,files,now,case,prior=historical
    with tempfile.TemporaryDirectory(prefix="renovo-original-dashboard-historical-") as dirname:
        directory=Path(dirname)
        for filename,contents in files.items():
            target=directory/filename
            require(target.is_relative_to(directory))
            target.parent.mkdir(parents=True,exist_ok=True)
            target.write_bytes(contents.encode())
        inp=dict(dir=dirname,config=files["renovate.json5"],allFiles=sorted(rows),captured=sorted(files),
                 now=now,catalogCases=[{k:v for k,v in case.items()if k!="response_catalogs_sha256"}],collectArtifacts=False)
        path=directory/".dashboard-probe.json"
        path.write_text(json.dumps(inp))
        env={"PATH":os.environ["PATH"],"TZ":"UTC","LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true",
             "ORIGINAL_COMPLETE_TREE_INPUT":str(path)}
        proc=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={dirname}",
            "--input-type=module","-e",probe()],cwd=reference,env=env,capture_output=True,timeout=180)
        if proc.returncode:
            raise ValueError("fixed ordinary historical dashboard source failed: "+proc.stderr.decode(errors="replace")[-2000:])
        raw=load(proc.stdout)
    require(not raw["missing_content_matches"] and not raw["actual_external_verified"])
    report,=raw["branch_witness"]
    data=report.pop("source_dashboard_metadata")
    old={k:v for k,v in prior["source_report"].items()if k!="source_literal_artifact_witness"}
    equal(report,old)
    result=validate_metadata(data,old)
    major,=[r for r in result["branches"] if r["source_branch"]==old_history["source_branch_history"]["source_branch"]]
    equal([major["source_branch"],major["base_branch"],major["pr_title"]],
          [old_history["source_branch_history"][k]for k in ("source_branch","base_branch","pr_title")])
    equal(sum(len(f["deps"])for f in result["package_files"]),len(raw["inventory"]))
    return result


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root","tree-json","public-root","supplied-source-json"):
        p.add_argument("--"+name,required=True,type=Path)
    p.add_argument("--capture",action="store_true")
    p.add_argument("--output",type=Path)
    a=p.parse_args()
    history,old_history,fixed,source,historical=source_inputs(a.reference_root,a.tree_json,a.public_root,a.supplied_source_json)
    summary=dict(common_branches=7,historical_branches=4,common_inventory=50,source_only=not a.capture,
                 all_live_branch_results_observed=False,external_issue_operations=0,security_section_executed=False)
    if a.capture:
        projects=actual_common(a.reference_root,a.tree_json,a.public_root,a.supplied_source_json,history,source)
        historical_data=actual_historical(a.reference_root,historical,old_history)
        result=dict(schema=1,revision=REVISION,source_branch_witness_sha256=SOURCE_SHA,
            original_fixture_sha256=RAW_SHA,common_history_sha256=COMMON_HISTORY_SHA,
            historical_history_sha256=HISTORICAL_HISTORY_SHA,historical_witness_sha256=HISTORICAL_SHA,
            source_observations={p:fixed["projects"][p]["expected_pin_receipt"]["source_observation_sha256"] for p in projects},
            historical_observation_sha256=OBSERVATION_SHA,common=projects,historical=historical_data)
        raw=(json.dumps(result,ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
        if a.output:
            with a.output.open("xb") as f: f.write(raw)
        summary.update(raw_sha256=sha(raw),bytes=len(raw),
            ordinary_sections={p:dict(branches=len(v["branches"]),inventory=sum(len(f["deps"])for f in v["package_files"]),
                osv_summary=v["config"]["osv_summary"],detected_bytes=len(v["detected_dependencies_markdown"].encode()))
                for p,v in (projects|{"separate_historical_eslint":historical_data}).items()})
    print(json.dumps(summary,indent=2))


if __name__=="__main__":
    main()
