"""Compare pre-lookup Go module declaration types and ordered opt-ins."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify

TYPED_FILE = "go.mod"
TYPED_SOURCE = """module example.invalid/test

go 1.23
toolchain go1.24.1

require example.invalid/runtime v1.0.0
require (
    example.invalid/second v1.0.0
    example.invalid/held v1.0.0 // indirect
    example.invalid/active v1.0.0 // indirect
    example.invalid/forced v1.0.0 // indirect
    example.invalid/ignored v1.0.0 // indirect
)
"""
TYPED_RULES = [
    dict(matchManagers=["gomod"], matchDepTypes=["require", "indirect", "toolchain"], groupName="{{depType}}"),
    dict(matchDepTypes=["indirect"], matchPackageNames=["example.invalid/active", "example.invalid/forced",
                                                        "example.invalid/ignored"], enabled=True),
    dict(matchDepTypes=["indirect"], matchPackageNames=["example.invalid/forced"], enabled=False),
    dict(matchDepTypes=["indirect"], ignoreDeps=["example.invalid/ignored"]),
]
TOOL_BASE = """module example.invalid/root

go 1.24

require (
    example.invalid/project v1.0.0 // indirect
    example.invalid/project/sub v1.0.0 // indirect
    example.invalid/project/sub2 v1.0.0 // indirect
    example.invalid/other v1.0.0 // indirect
)
"""
TOOLS = [
    "tool example.invalid/project/sub/cmd/agent\n",
    "tool (\n    example.invalid/project/sub/cmd/agent\n    example.invalid/other\n)\n",
    "tool example.invalid/project/subset/tool\n",
    "tool example.invalid/projectextra\n",
    "tool example.invalid/project/sub2\n",
]
PROMOTED = [["project/sub"], ["project/sub", "other"], ["project"], [], ["project/sub2"]]

AGE_SOURCE = """module example.invalid/check

require (
    example.invalid/older v1.0.0
    example.invalid/newer v1.0.0
    example.invalid/held v1.0.0 // indirect
)
"""
AGE_POLICY = dict(groupName="recent", packageRules=[dict(matchCurrentAge=">= 1 day", groupName="old")])
AGES = {"example.invalid/older": 86400, "example.invalid/newer": 86399}

PROBE = """
import { readFileSync } from 'node:fs';
import { extractPackageFile } from './lib/modules/manager/gomod/extract.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
import { compile } from './lib/util/template/index.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
import { GlobalConfig } from './lib/config/global.ts';
import { getConfig } from './lib/config/defaults.ts';
import { getDatasourceFor } from './lib/modules/datasource/common.ts';
import { lookupUpdates } from './lib/workers/repository/process/lookup/index.ts';
import {mock} from 'node:test';
GlobalConfig.set({localDir:process.cwd()});
mock.timers.enable({apis:['Date'],now:1700000000000});
const {source,packageRules,tools,ageSource,policy,ages}=JSON.parse(readFileSync(0,'utf8'));
const typed=[];
for (const dep of extractPackageFile(source).deps) {
  if (dep.skipReason) throw Error();
  if (dep.depType==='golang') continue;
  normalizeDepNames(dep);
  const initial = {enabled:true,ignoreDeps:[],...dep,manager:'gomod',packageFile:'go.mod',packageRules};
  const p=await applyPackageRules(initial,'pre-lookup');
  typed.push([dep.depName,dep.depType,dep.enabled ?? true,p.enabled,p.ignoreDeps.includes(dep.depName),
              compile(p.groupName,p)]);
}
const promoted=tools.map(text=>{
  const deps=extractPackageFile(text).deps.filter(dep=>dep.depType!=='golang');
  if (deps.length!==4 || deps.some(dep=>dep.skipReason || dep.depType!=='indirect')) throw Error();
  return deps.filter(dep=>dep.enabled!==false).map(dep=>dep.depName);
});
const registry=getDatasourceFor('go');
const labels={};
for (const dep of extractPackageFile(ageSource).deps) {
  if (dep.skipReason || dep.datasource!=='go' || dep.currentValue!=='v1.0.0') throw Error();
  normalizeDepNames(dep);
  const options=await applyPackageRules({...getConfig(),...policy,...dep,manager:'gomod',packageFile:'go.mod'});
  if (options.enabled===false) {
    if (dep.depName!=='example.invalid/held') throw Error();
    continue;
  }
  const timestamp=new Date(Date.now()-1000*ages[dep.depName]).toISOString();
  let queried=false;
  registry.getReleases=async()=>{
    queried=true;
    return {releases:[{version:'v1.0.0',releaseTimestamp:timestamp},
                      {version:'v1.1.0',releaseTimestamp:new Date(Date.now()-1000).toISOString()}]};
  };
  const {val,err}=(await lookupUpdates(options)).unwrap();
  if (!queried || err || val.currentVersion!=='v1.0.0' || val.currentVersionTimestamp!==timestamp ||
      val.updates.length!==1 || val.updates[0].newValue!=='v1.1.0') throw Error();
  labels[dep.depName]=(await applyPackageRules({...options,currentVersionTimestamp:val.currentVersionTimestamp})).groupName;
}
console.log(JSON.stringify({typed,promoted,labels}));
"""

EXPECTED = [
    ["go", "toolchain", True, True, False, "toolchain"],
    ["example.invalid/runtime", "require", True, True, False, "require"],
    ["example.invalid/second", "require", True, True, False, "require"],
    ["example.invalid/held", "indirect", False, False, False, "indirect"],
    ["example.invalid/active", "indirect", False, True, False, "indirect"],
    ["example.invalid/forced", "indirect", False, False, False, "indirect"],
    ["example.invalid/ignored", "indirect", False, True, True, "indirect"],
]


def reference(root):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        input=json.dumps(dict(source=TYPED_SOURCE, packageRules=TYPED_RULES,
                              ageSource=AGE_SOURCE, policy=AGE_POLICY, ages=AGES,
                              tools=[TOOL_BASE + line for line in TOOLS])).encode(),
        cwd=root, timeout=300, check=True, capture_output=True,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    result = load(proc.stdout)
    require(result["promoted"] == [["example.invalid/" + name for name in names] for names in PROMOTED])
    rows = result["typed"]
    require(json.dumps(rows) == json.dumps(EXPECTED))
    require(result["labels"] == {"example.invalid/older": "old", "example.invalid/newer": "recent"})
    return rows, result["labels"]


def compare(reference_data, binary):
    rows, labels = reference_data
    groups = {}
    releases = {}
    for name, kind, _, enabled, ignored, label in rows:
        if enabled and not ignored:
            groups.setdefault(label, []).append(name)
            if kind == "toolchain":
                releases["golang-version:go"] = ["1.24.2"]
            else:
                releases["go:" + name] = ["v1.0.1"]
    inputs = dict(files={TYPED_FILE: TYPED_SOURCE}, releases=releases,
                  config=json.dumps(dict(packageRules=TYPED_RULES, groupSingleUpdates=True)))

    def invoke(*args):
        proc = subprocess.run([binary, *args], input=json.dumps(inputs).encode(), timeout=30,
                              check=True, capture_output=True, env={})
        require(not proc.stderr)
        return load(proc.stdout)

    initial = invoke("plan")
    require(initial["dependencies"] == len(rows) and not initial["warnings"])
    require(len(initial["groups"]) == len(groups))
    final = TYPED_SOURCE
    for group in initial["groups"]:
        label = group["name"]
        require(group["display_group_name"] == label)
        job, = group["jobs"]
        names = sorted(u["dep"]["name"] for u in job["updates"])
        require(job["manager"] == "gomod" and names == sorted(groups.pop(label)))
        patch = TYPED_SOURCE
        for name in names:
            before, after = (("toolchain go1.24.1", "toolchain go1.24.2") if name == "go" else
                             (name + " v1.0.0", name + " v1.0.1"))
            patch = patch.replace(before, after)
            final = final.replace(before, after)
        require(invoke("patch", label) == {TYPED_FILE: patch})
    require(not groups)
    inputs["files"] = {TYPED_FILE: final}
    again = invoke("plan")
    require(again["dependencies"] == len(rows) and not again["warnings"] and not again["groups"])


    for directive, names in zip(TOOLS, PROMOTED, strict=True):
        source = TOOL_BASE + directive
        inputs.update(files={TYPED_FILE: source}, config="{groupName:'{{depType}}'}",
                      releases={"go:example.invalid/" + key: ["v1.0.1"] for key in names})
        result = invoke("plan")
        require(result["dependencies"] == 4 and not result["warnings"])
        if not names:
            require(not result["groups"])
            continue
        group, = result["groups"]
        require(group["name"] == "indirect")
        patch = source
        for key in names:
            prefix = "example.invalid/" + key
            patch = patch.replace(prefix + " v1.0.0", prefix + " v1.0.1")
        require(invoke("patch", "indirect") == {TYPED_FILE: patch})
        inputs["files"] = {TYPED_FILE: patch}
        again = invoke("plan")
        require(not again["groups"] and not again["warnings"])


    inputs.update(files={TYPED_FILE: AGE_SOURCE}, config=json.dumps(AGE_POLICY),
                  releases={"go:" + name: ["v1.1.0"] for name in AGES},
                  time=dict(now=1700000000, published={
                      "go:" + name: {"v1.0.0": 1700000000 - seconds} for name, seconds in AGES.items()
                  }))
    result = invoke("plan")
    require(result["dependencies"] == 3 and not result["warnings"] and len(result["groups"]) == 2)
    for group in result["groups"]:
        job, = group["jobs"]
        update, = job["updates"]
        name = update["dep"]["name"]
        require(labels.pop(name) == group["name"] and update["next"] == "v1.1.0")
        expected = AGE_SOURCE.replace(name + " v1.0.0", name + " v1.1.0")
        require(invoke("patch", group["name"]) == {TYPED_FILE: expected})
    require(not labels)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        compare(reference(args.root), args.binary.resolve(strict=True))
        print(json.dumps(dict(revision=REVISION, typed=7, groups=3, edits=4, held=3, tool_cases=len(TOOLS), age_groups=len(AGES))))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        sys.exit("Go declaration comparison failed")
