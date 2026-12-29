"""Offline projection of a pnpm/action-setup input alongside its action tag."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from compare import REVISION, load, require
from groups_oracle import verify

FILE = ".github/workflows/ci.yml"
CASES = (("9", "9.1.2", "9.9.3", "9"), ("9", "9.1.2", "10.2.7", "10"),
         ("'9.1'", "9.1.2", "10.2.7", "10.2"), ("9.1.2", "9.1.2", "10.2.7", "10.2.7"))
TYPED = """jobs:
  release:
    uses: 'example/tools/.github/workflows/release.yaml@v1'
  test:
    runs-on: ubuntu-22.04
    steps:
      - uses: pnpm/action-setup@v3
        with:
          version: 9
"""
RULES = [
    dict(matchManagers=["github-actions"], matchDepTypes=["*", "!action", "!workflow"], enabled=False),
    dict(matchDepTypes=["action", "workflow"], groupName="references"),
    dict(matchDepTypes=["/^uses-/"], enabled=True, groupName="tools"),
]
PROBE = """
import {readFileSync} from 'node:fs';
import {extractPackageFile} from './lib/modules/manager/github-actions/extract.ts';
import {actionsLockFile} from './lib/modules/manager/github-actions/common.ts';
import * as memory from './lib/util/cache/memory/index.ts';
import {buildCacheKey} from './lib/util/cache/package/key.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import npm from './lib/modules/versioning/npm/index.ts';
memory.init();
memory.set(buildCacheKey('github-actions', actionsLockFile), Promise.resolve({type:'missing'}));
const rows = [];
const {cases,typed,file:typedFile,packageRules} = JSON.parse(readFileSync(0,'utf8'));
for (const [file,source,currentVersion,newVersion] of cases) {
  const {deps} = await extractPackageFile(source,file,{});
  if (deps.length !== 2 || deps.some(dep => dep.skipReason)) throw Error('Expected two dependencies');
  const [action,input] = deps;
  const {currentValue} = input;
  const next = npm.getNewValue({currentValue,currentVersion,newVersion,rangeStrategy:'replace'});
  rows.push([action.depName,action.datasource,action.currentValue,input.packageName,input.datasource,
             input.depType,currentValue,next]);
}
const {deps} = await extractPackageFile(typed,typedFile,{});
const types = [];
for (const dep of deps) {
  if (dep.skipReason) throw Error('Expected enabled extraction');
  const p = await applyPackageRules({...dep,manager:'github-actions',packageFile:typedFile,
    enabled:true,packageRules});
  types.push([dep.depType,dep.packageName ?? dep.depName,p.enabled,p.groupName ?? null]);
}
console.log(JSON.stringify({rows,types}));
"""


def workflow(value):
    return f"""jobs:
  test:
    steps:
      - name: Install
        uses: pnpm/action-setup@v3
        with:
          version: {value} # retain
"""


def reference(root):
    verify(root)
    data = [(FILE, workflow(value), current, target) for value, current, target, _ in CASES]
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        input=json.dumps(dict(cases=data, file=FILE, typed=TYPED, packageRules=RULES)).encode(),
        check=True, timeout=300, capture_output=True,
    )
    report = load(proc.stdout)
    require(sorted(report["types"]) == [
        ["action", "pnpm/action-setup", True, "references"],
        ["github-runner", "ubuntu", False, None],
        ["uses-with", "pnpm", True, "tools"],
        ["workflow", "example/tools", True, "references"],
    ])
    return report["rows"]


def compare(rows, binary):
    with tempfile.TemporaryDirectory() as work:
        for row, (value, current, target, expected) in zip(rows, CASES, strict=True):
            label = value.strip("'")
            require(row == ["pnpm/action-setup", "github-tags", "v3", "pnpm", "npm",
                            "uses-with", label, expected])
            inputs = dict(files={FILE: workflow(value)}, config="{versioning:'loose'}",
                          releases={"github-tags:pnpm/action-setup": ["v3"], "npm:pnpm": [current, target]})

            def invoke(*args):
                result = subprocess.run([binary, *args], input=json.dumps(inputs).encode(), env={}, cwd=work,
                                        timeout=30, check=True, capture_output=True)
                return json.loads(result.stdout)

            action = dict(manager="github-actions", file=FILE, name=row[0], datasource=row[1], current=row[2])
            tool = dict(action, name=row[3], datasource=row[4], current=label)
            require(invoke("extract") == [action, tool])
            plan = invoke("plan")
            require(plan["dependencies"] == 2 and not plan["warnings"])
            if expected == label:
                require(not plan["groups"])
                continue
            group, = plan["groups"]
            job, = group["jobs"]
            require(job["updates"] == [dict(dep=tool, next=expected)])
            inputs["files"] = invoke("patch", group["name"])
            require(inputs["files"] == {FILE: workflow(value.replace(label, expected))})
            require(invoke("extract") == [action, dict(tool, current=expected)])
            again = invoke("plan")
            require(not again["groups"] and not again["warnings"])
        inputs.update(files={FILE: workflow("9")}, releases={"github-tags:pnpm/action-setup": ["v4"]},
                      config="{versioning:'loose',packageRules:[{matchManagers:['github-actions'],"
                             "matchDatasources:['npm'],enabled:false}]}")
        plan = invoke("plan")
        require(not plan["warnings"])
        group, = plan["groups"]
        require(invoke("patch", group["name"]) == {FILE: workflow("9").replace("@v3", "@v4")})


        inputs.update(files={FILE: TYPED},
                      releases={"github-tags:pnpm/action-setup": ["v4"], "github-tags:example/tools": ["v2"],
                                "npm:pnpm": ["10.2.7"]},
                      config=json.dumps(dict(versioning="loose", packageRules=RULES, groupSingleUpdates=True)))
        plan = invoke("plan")
        require(plan["dependencies"] == 4 and not plan["warnings"])
        require(sorted(group["name"] for group in plan["groups"]) == ["references (major)", "tools (major)"])
        changed = TYPED.replace("@v1", "@v2").replace("@v3", "@v4")
        require(invoke("patch", "references (major)") == {FILE: changed})
        require(invoke("patch", "tools (major)") == {FILE: TYPED.replace("version: 9", "version: 10")})
        inputs["files"] = {FILE: changed.replace("version: 9", "version: 10")}
        again = invoke("plan")
        require(not again["groups"] and not again["warnings"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        compare(reference(args.root), args.binary.resolve(strict=True))
        print(json.dumps(dict(revision=REVISION, tool_edits=3, same_line=1, independent_action=1, typed=4), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Workflow pnpm input comparison failed")


if __name__ == "__main__":
    main()
