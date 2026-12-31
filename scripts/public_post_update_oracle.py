"""Compare fixed public post-update option sets, preserving worker holds."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from best_practices_oracle import ESLINT, PI, ROOT, equal
from compare import REVISION, load, require
from group_merge_oracle import BASE, invoke
from public_corpus import read_files
from public_commit_table_oracle import cases as table_cases, capture as capture_table, validate, native_request, digest

HIGHEST="yarnDedupeHighest"
FEWER="yarnDedupeFewer"
PNPM="pnpmDedupe"
# Stable native typed order, compared as a set because the pinned worker
# uses includes() and its package-rule expansion may append duplicates.
ORDER=[PNPM,FEWER,HIGHEST]
TRUSTED=[[],ORDER]

SYNTHETIC=[
    ("root",{"postUpdateOptions":[HIGHEST]},[[HIGHEST],[HIGHEST]]),
    ("second-only",{"packageRules":[{"matchPackageNames":["tool-b"],"postUpdateOptions":[HIGHEST]}]},[[],[HIGHEST]]),
    ("first-only",{"packageRules":[{"matchPackageNames":["tool-a"],"postUpdateOptions":[HIGHEST]}]},[[HIGHEST],[]]),
    ("merged",{"postUpdateOptions":[HIGHEST],"packageRules":[{"matchPackageNames":["tool-a"],"postUpdateOptions":[FEWER]}]},
     [[FEWER,HIGHEST],[HIGHEST]]),
    ("repeat-root",{"postUpdateOptions":[HIGHEST,HIGHEST]},[[HIGHEST],[HIGHEST]]),
    ("runtime-mismatch",{"postUpdateOptions":[PNPM]},[[PNPM],[PNPM]]),
]


def lock_profile(case,path,contents,runtime,version,expected):
    return dict(case,lock=dict(base=BASE,path=path,contents=contents,sha256=digest(contents)),
                runtime=runtime,runtime_version=version,expected_options=expected)


def cases(public):
    inventory=load((ROOT/"fixtures/public-corpus.json").read_bytes())
    result=[]
    for case in table_cases(public)[:2]:
        project=case["project"]
        if project==ESLINT:
            path,runtime,version,opts="yarn.lock","yarn_classic","1.22.22",[[HIGHEST],[HIGHEST]]
        else:
            equal(project,PI)
            path,runtime,version,opts="pnpm-lock.yaml","pnpm","12.26.0",[[],[]]
        lock=read_files(public/project,{path:inventory[project]["files"][path]})[path]
        result.append(lock_profile(case,path,lock,runtime,version,opts))
    for label,root,options in SYNTHETIC:
        raw=json.dumps(dict(extends=["config:best-practices"],groupName="sample",groupSingleUpdates=True,**root))
        case=dict(project=label,group="sample",raw=raw,manifest=json.dumps({"dependencies":{"tool-b":"1.0.0","tool-a":"1.0.0"}}),
                  proposals={"tool-a":["1.0.0","1.0.0","1.0.1"],"tool-b":["1.0.0","1.0.0","1.0.1"]},rows=0)
        result.append(lock_profile(case,"yarn.lock","# yarn lockfile v1\n","yarn_classic","1.22.22",options))
    return result


def capture(root,profiles):
    # The upstream branch-option projection does not need lock contents,
    # runtime observations or our trusted allowlist. Do not transmit them.
    reduced=[{key:case[key] for key in ("raw","manifest","proposals","group")} for case in profiles]
    return capture_table(root,reduced)


def canonical(options):
    require(isinstance(options,list) and all(isinstance(item,str) and item in ORDER for item in options))
    return [option for option in ORDER if option in options]


def reference(case,row):
    group,observed=validate(case,row)
    member_options=[canonical(member["options"]) for member in row["members"]]
    equal(member_options,case["expected_options"])
    branch=canonical(row["branch_options"])
    equal(branch,member_options[0])
    return group,observed,branch,member_options


def expected(case,branch,members,allowed):
    mixed=any(options!=branch for options in members)
    effects=[]
    if mixed:
        outcome="mixed_member_options"
    elif not branch:
        outcome="no_options"
    else:
        outcome="held"
        for option in branch:
            if option not in allowed:
                status="held_by_trusted_policy"
            elif not ((case["runtime"]=="yarn_classic" and option in (HIGHEST,FEWER)) or
                      (case["runtime"]=="pnpm" and option==PNPM)):
                status="not_applicable_to_runtime"
            else:
                status="worker_unimplemented"
            effects.append(dict(option=option,status=status))
    return dict(schema=1,full_config_supported=False,expected_base=BASE,branch_options=branch,
                member_options=members,outcome=outcome,effects=effects,executable=False)


def compare_one(binary,case,row):
    group,observed,branch,members=reference(case,row)
    migration=subprocess.run([binary,"migrate"],input=case["raw"].encode(),env={},capture_output=True,timeout=15,check=True)
    require(not migration.stderr)
    equal(load(migration.stdout),row["original"])
    checks=0
    for config in (case["raw"],migration.stdout.decode()):
        for reverse in (False,True):
            ordered=dict(group,updates=group["updates"][::-1] if reverse else group["updates"])
            scope=native_request(case,ordered,observed[::-1],config)
            for allowed in TRUSTED:
                request=dict(scope=scope,lock=case["lock"],
                             trusted=dict(base=BASE,runtime=case["runtime"],
                                          runtime_version=case["runtime_version"],allowed_options=allowed))
                equal(invoke(binary,"inspect-best-practices-post-update",request),expected(case,branch,members,allowed))
                checks+=1
    return checks


def compare(root,binary,public):
    profiles=cases(public)
    rows=capture(root,profiles)
    checks=sum(compare_one(binary,case,row) for case,row in zip(profiles,rows,strict=True))
    return dict(revision=REVISION,public_configs=2,synthetic_configs=len(SYNTHETIC),
                option_comparisons=checks,worker_executions=0,different=0)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path,required=True)
    parser.add_argument("--public",type=Path,required=True)
    args=parser.parse_args()
    try:
        print(json.dumps(compare(args.root,args.binary.resolve(strict=True),args.public),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        sys.exit("Public post-update option comparison failed or unavailable")
