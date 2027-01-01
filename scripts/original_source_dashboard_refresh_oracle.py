"""Exact ordinary source dashboard checked-marker refresh comparison.

The three fixed original ordinary bodies are actual source helper outputs.
Only the pinned pure ordinary parser and refresh carry loop are evaluated,
with in-memory cached/fresh body observations. No actual issue read/write
or create/rebase approval is represented.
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
from original_source_auto_rebase_oracle import evaluate
from original_source_dashboard_metadata_oracle import SOURCE_FILES

ROOT=Path(__file__).resolve().parents[1]
BODY_SHA="6c7ca0dc214a643e2fa5764a3568bafed29709e462c91eeb524ed010f5d0490d"
UTIL_SHA={
    "lib/util/regex.ts":"25610f4481e697f2178d34a70f4b1b59c62a7ec4af1e39880935012d7076f7fa",
    "lib/util/string.ts":"1ddec1aa925f3749025f660f62497e46f155138331d92b55641dd33c17be8334",
}


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def checked(path,digest):
    raw=path.read_bytes();equal(sha(raw),digest);return load(raw)


def marker(comment,checked=False):
    return f" - [{'x' if checked else ' '}] <!-- {comment} -->"


def marked(body,comments):
    for comment in comments:
        text=marker(comment)
        equal(body.count(text),1)
        body=body.replace(text,marker(comment,True),1)
    return body


def body_readback(body):
    return dict(issue_number=42,body=body,body_sha256=sha(body.encode()))


def cases(reference):
    for path,digest in (SOURCE_FILES|UTIL_SHA).items():
        equal(sha((reference/path).read_bytes()),digest)
    fixed=checked(ROOT/"tests/support/original_source_dashboard_bodies.json",BODY_SHA)
    rows={r["name"]:r for r in fixed["rows"]}
    e="eslint_common";p="pi_common";h="eslint_historical_closed"
    first="rebase-branch=renovate/pin-dependencies"
    second="rebase-branch=renovate/definitelytyped"
    closed="recreate-branch=renovate/compare-versions-6.x"
    rate="unlimit-branch=renovate/pin-dependencies"
    rate_bulk="create-all-rate-limited-prs"
    pending="unpend-branch=renovate/github-actions-non-major-updates"
    approve="approve-branch=renovate/jdx-jactionlint-replacement"
    schedule="unschedule-branch=renovate/lock-file-maintenance"
    # Exact ordinary previous/cached checked inputs and newly observed fresh
    # user state. Already processed cached selections are deliberately not
    # carried again, matching the fixed source refresh loop.
    definitions=[
        ("ordinary_cached_noop",e,[],None,[]),
        ("ordinary_new_open_branch_check",e,[first],[first,second],[second]),
        ("ordinary_already_processed_check",e,[first],[first],[]),
        ("ordinary_historical_new_closed_check",h,[rate],[rate,closed],[closed]),
        ("ordinary_historical_bulk_rate",h,[closed],[closed,rate_bulk],
            ["unlimit-branch=renovate/pin-dependencies","unlimit-branch=renovate/definitelytyped"]),
        ("ordinary_pi_approval_and_schedule",p,[pending],[pending,approve,schedule],[approve,schedule]),
        ("ordinary_open_bulk_flag_not_carried",e,[first],[first,"rebase-all-open-prs"],[]),
    ]
    out=[]
    for name,scope,cached_checks,fresh_checks,expected in definitions:
        row=rows[scope]
        current=row["ordinary_body"]
        equal(sha(current.encode()),row["ordinary_body_sha256"])
        cached=marked(current,cached_checks)
        fresh=marked(current,fresh_checks) if fresh_checks is not None else None
        readback=dict(complete=True,cached=body_readback(cached),fresh=body_readback(fresh) if fresh is not None else None)
        request=copy.deepcopy(row["request"])
        request["source_dashboard"]["refresh"]=dict(previous_branches=copy.deepcopy(request["source_dashboard"]["branches"]),readback=readback)
        expected_branches=[]
        for comment in expected:
            action,branch=comment.split("-branch=",1)
            expected_branches.append(dict(source_branch=branch,action=action,carried=True))
        expected_branches.sort(key=lambda x:x["source_branch"])
        expected_review=dict(status="unchanged" if cached==current else "would_update",issue_number=42,
                would_update=cached!=current,proposed_ordinary_body=None if cached==current else marked(current,expected),
                checked_branches=expected_branches,actual_issue_operation=False,operation_authorized=False)
        out.append(dict(name=name,scope=scope,request=request,current=current,
                        cached=cached,fresh=fresh,expected=expected_review))
    return out


PROBE=r"""
import {readFileSync} from 'node:fs';
import {stripTypeScriptTypes} from 'node:module';
import {regEx} from './lib/util/regex.ts';
import {coerceString} from './lib/util/string.ts';
const cases=JSON.parse(readFileSync(0,'utf8'));
const source=readFileSync('./lib/workers/repository/dependency-dashboard.ts','utf8');
function between(start,end){
 const a=source.indexOf(start),b=source.indexOf(end,a+start.length);
 if(a<0||b<=a)throw Error('fixed ordinary refresh source boundary missing '+start);
 return source.slice(a,b);
}
const parser=between('const rateLimitedRe','export async function readDashboardBody');
const loop=between('      const { dependencyDashboardChecks } = parseDashboardIssue(\n        coerceString(updatedIssue.body),',
                   "    }\n  }\n\n  if (GlobalConfig.get('dryRun'))");
const wrapper=stripTypeScriptTypes('function render(regEx,coerceString,issueBody,cachedBody,freshBody){\n'+parser+
 '\n if(cachedBody===issueBody)return {status:"unchanged",body:null,checks:[]};'+
 '\n const config=parseDashboardIssue(cachedBody); const updatedIssue={body:freshBody}; const initial=issueBody;\n'+loop+
 '\n const checks=Object.entries(dependencyDashboardChecks).map(([source_branch,action])=>({source_branch,action,carried:initial.includes(getCheckbox(action+"-branch="+source_branch))})).sort((a,b)=>a.source_branch<b.source_branch?-1:a.source_branch>b.source_branch?1:0);\n return {status:"would_update",body:issueBody,checks};\n}',{mode:'transform'});
const render=new Function(wrapper+'\n;return render;')();
const result=[];
for(const c of cases){
 const actual=render(regEx,coerceString,c.current,c.cached,c.fresh);
 result.push({name:c.name,status:actual.status,issue_number:42,would_update:actual.status==='would_update',
  proposed_ordinary_body:actual.body,checked_branches:actual.checks,actual_issue_operation:false,operation_authorized:false});
}
console.log(JSON.stringify({result}));
"""


def actual_source(reference,test_cases):
    proc=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],
        cwd=reference,env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"},
        input=json.dumps(test_cases).encode(),capture_output=True,timeout=60)
    if proc.returncode:
        raise ValueError("ordinary source refresh fragment failed: "+proc.stderr.decode(errors="replace")[-2000:])
    actual=load(proc.stdout)["result"]
    equal(actual,[dict(name=c["name"],**c["expected"])for c in test_cases])
    return len(actual)


def native(binary,test_cases):
    for c in test_cases:
        req=c["request"];report=evaluate(binary,req)
        equal(report["source_dashboard"].pop("refresh"),c["expected"])
        legacy=copy.deepcopy(req);legacy["source_dashboard"].pop("refresh")
        equal(report,evaluate(binary,legacy))
    return len(test_cases)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true")
    p.add_argument("--binary",type=Path)
    p.add_argument("--freeze",type=Path)
    a=p.parse_args()
    test_cases=cases(a.reference_root)
    summary=dict(expected_cases=len(test_cases),
        source_reference_cases=actual_source(a.reference_root,test_cases) if a.source_reference else 0,
        native_cases=native(a.binary.resolve(),test_cases) if a.binary else 0,
        source_only=not a.source_reference and a.binary is None,external_issue_operations=0,operation_authorized=False)
    if a.freeze:
        raw=(json.dumps(dict(schema=1,original_body_fixture_sha256=BODY_SHA,
            cases=[dict(name=c["name"],request=c["request"],expected=c["expected"])for c in test_cases]),ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
        a.freeze.write_bytes(raw);summary["fixture_sha256"]=sha(raw)
    print(json.dumps(summary,indent=2))


if __name__=="__main__":
    main()
