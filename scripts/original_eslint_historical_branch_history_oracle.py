"""Separate fixed historical ordinary branch recreation/presentation source fact.

Reuse the already frozen original historical compare-versions response and
independent actual source branch/literal witness. No live registry or provider,
source project runtime, package, workflow or Git execution. Optional allocated
source capture runs only pinned branchify with prior mocked metadata.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
from best_practices_oracle import ESLINT, equal
from compare import REVISION, load, require
from original_complete_tree_full_fixture import checked
from original_complete_tree_source_oracle import PROBE, verify
from original_eslint_historical_major_source import SCENARIO, SOURCE_BRANCH, source_case

ROOT = Path(__file__).resolve().parents[1]
HISTORICAL_SHA = "c933b53986a39e3e7d356aea8fa77796528bac1c40fcc5c5097e218acf92ad53"
OBSERVATION_SHA = "7bf34055202dd8dc6508ecb87a09a75e02253ccb891fbb046e9d92d478d9fd70"


def expected(tree, public):
    source, rows, files = checked(tree, public)[ESLINT]
    raw = gzip.decompress((ROOT/"fixtures/original-complete-tree-source/historical-eslint-compare-versions.reference.json.gz").read_bytes())
    equal(hashlib.sha256(raw).hexdigest(), HISTORICAL_SHA)
    prior = load(raw)
    now, case = source_case()
    equal(case, prior["catalog"])
    equal([source["commit"], source["tree"], now], [prior["source_commit"], prior["source_tree"], prior["source_report"]["now"]])
    branch, = [b for b in prior["source_report"]["branches"] if b["name"]==SOURCE_BRANCH]
    member, = branch["members"]
    equal([member["name"],member["current_value"],member["value"],member["type"]],
          ["compare-versions","^3.6.0","^6.1.0","major"])
    return source, rows, files, now, case, prior


def capture(root, tree, public):
    verify(root)
    source, rows, files, now, case, prior = expected(tree, public)
    # Additional observation only after the unmodified finalized source
    # branch generator. Existing source branch and member outputs preserved.
    marker = "   if(input.collectArtifacts){report.source_literal_artifact_witness=[];"
    insertion = """   report.source_history=planned.branches.map(b=>({
    source_branch:b.branchName,base_branch:b.baseBranch??null,pr_title:b.prTitle,
    branch_prefix:b.branchPrefix??null,branch_prefix_old:b.branchPrefixOld??null,
    recreate_when:b.recreateWhen??null,recreate_closed:b.recreateClosed??null,
    members:b.upgrades.map(u=>({identity:update(u),recreate_when:u.recreateWhen??null,recreate_closed:u.recreateClosed??null}))
   }));
"""
    require(PROBE.count(marker)==1)
    probe = PROBE.replace(marker, insertion+marker)
    with tempfile.TemporaryDirectory(prefix="renovo-eslint-historical-branch-history-") as dirname:
        d=Path(dirname)
        for filename, contents in files.items():
            target=d/filename
            require(target.is_relative_to(d))
            target.parent.mkdir(parents=True,exist_ok=True)
            target.write_bytes(contents.encode())
        inp=dict(dir=dirname,config=files["renovate.json5"],allFiles=sorted(rows),captured=sorted(files),now=now,
                 catalogCases=[{k:v for k,v in case.items()if k!="response_catalogs_sha256"}],collectArtifacts=False)
        data=d/".historical-history-probe.json"
        data.write_text(json.dumps(inp))
        env={"PATH":os.environ["PATH"],"TZ":"UTC","LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true",
             "ORIGINAL_COMPLETE_TREE_INPUT":str(data)}
        args=["node","--permission","--allow-fs-read=.",f"--allow-fs-read={dirname}",f"--allow-fs-write={dirname}",
              "--input-type=module","-e",probe]
        result=subprocess.run(args,cwd=root,env=env,capture_output=True,timeout=180)
        if result.returncode:
            raise ValueError(result.stderr.decode(errors="replace")[-2000:])
        captured=load(result.stdout)
    require(not captured["missing_content_matches"] and not captured["actual_external_verified"])
    report, = captured["branch_witness"]
    history=report.pop("source_history")
    equal(report,{k:v for k,v in prior["source_report"].items() if k!="source_literal_artifact_witness"})
    equal(len(history),len(report["branches"]))
    for row, branch in zip(history,report["branches"],strict=True):
        equal(row["source_branch"],branch["name"])
        equal([m.pop("identity") for m in row["members"]],branch["members"])
        require(isinstance(row["pr_title"],str) and row["pr_title"] and isinstance(row["recreate_closed"],bool))
    chosen, = [r for r in history if r["source_branch"]==SOURCE_BRANCH]
    return dict(schema=1,revision=REVISION,source_commit=source["commit"],source_tree=source["tree"],
                scenario=SCENARIO,source_observation_sha256=OBSERVATION_SHA,
                historical_witness_sha256=HISTORICAL_SHA,source_branch_history=chosen,
                actual_registry_verified=False,remote_stage=False,artifact_relation="separate_reviewed_historical_scope")


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root","tree-json","public-root"):p.add_argument("--"+name,type=Path,required=True)
    p.add_argument("--capture",action="store_true")
    p.add_argument("--output",type=Path)
    a=p.parse_args()
    if a.capture:
        result=capture(a.reference_root.resolve(),a.tree_json.resolve(),a.public_root.resolve())
        raw=(json.dumps(result,ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
        if a.output:a.output.write_bytes(raw)
        print(json.dumps(dict(result=result,bytes=len(raw),sha256=hashlib.sha256(raw).hexdigest()),indent=2))
    else:
        source,_,_,_,_,_=expected(a.tree_json,a.public_root)
        print(json.dumps(dict(source_commit=source["commit"],source_tree=source["tree"],source_branch=SOURCE_BRANCH,
                              source_observation_sha256=OBSERVATION_SHA,source_only=True,
                              exact_pr_title_observed=False,recreate_closed_observed=False),indent=2))


if __name__=="__main__":
    main()
