"""Offline reference for composite actions, Docker actions and reusable workflows."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import actions_fixture_oracle as matrix
from compare import REVISION, load, require
from groups_oracle import verify

PROBE = """
import {readFileSync} from 'node:fs';
import {extractPackageFile} from './lib/modules/manager/github-actions/extract.ts';
import {actionsLockFile} from './lib/modules/manager/github-actions/common.ts';
import * as memory from './lib/util/cache/memory/index.ts';
import {buildCacheKey} from './lib/util/cache/package/key.ts';
import {compile} from './lib/util/template/index.ts';
import {mock} from 'node:test';
import {api} from './lib/modules/versioning/github-actions/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
mock.timers.enable({apis:['Date'],now:1700000000000});
memory.init();
memory.set(buildCacheKey('github-actions', actionsLockFile), Promise.resolve({type:'missing'}));
const rows = [];
const {cases,fixtures} = JSON.parse(readFileSync(0,'utf8'));
for (const [file,source,newValue] of cases) {
  const {deps} = await extractPackageFile(source,file,{});
  for(const dep of deps) {
    if(dep.datasource!=='github-tags' || dep.currentDigest) continue;
    const currentValue=dep.currentValue;
    const aliases=['1.2.3','v1.2.3','V1.2.3','v1.2.3+build'];
    if (!api.isSingleVersion(currentValue) || !api.isStable(currentValue) ||
        !aliases.every(raw=>api.equals(raw,currentValue)) ||
        !api.equals('v1','v1.0.0') || api.isSingleVersion('v1') ||
        api.getNewValue({currentValue,newVersion:newValue,rangeStrategy:'replace'})!==newValue) throw Error();
    const currentVersionTimestamp=new Date(Date.now()-86400000).toISOString();
    const p=await applyPackageRules({...dep,manager:'github-actions',packageFile:file,currentVersionTimestamp,
        packageRules:[{matchCurrentAge:'>= 1 day',groupName:'existing'}]});
    if(p.groupName!=='existing') throw Error();
  }
  rows.push(deps.map(dep => {
    if (dep.skipReason) throw Error('Unexpected skipped dependency');
    const {depType,datasource,depName,packageName,currentValue,currentDigest,replaceString} = dep;
    const after = currentDigest ? null : compile(dep.autoReplaceStringTemplate,{...dep,newValue});
    return [depType,datasource,packageName ?? depName,currentValue,currentDigest ?? null,replaceString,after];
  }));
}
const inventory=[];
for (const [file,source] of fixtures) {
  const {deps}=await extractPackageFile(source,file,{});
  inventory.push(deps.map(d=>[d.depType,d.datasource,d.depName,d.currentValue ?? null,
    (d.currentDigest ?? d.currentDigestShort ?? '').length,d.skipReason ?? null]));
}
console.log(JSON.stringify({rows,inventory}));
"""

PIN = "a1" * 20
CASES = (
    (".github/workflows/bare.yml", """jobs:
  unit:
    steps:
      - uses: example/tools/sub@1.2.3
""", "action", "github-tags", "example/tools", "1.2.3", "1.3.0"),
    ("action.yml", """name: Composite
runs:
  using: composite
  steps:
    - name: Test
      uses: 'example/tools/check@v1.2.3'
""", "action", "github-tags", "example/tools", "v1.2.3", "v1.3.0"),
    (".github/actions/image/action.yaml", """runs:
  using: 'docker'
  image: "docker://busybox:1.37.0-glibc"
""", "docker", "docker", "busybox", "1.37.0-glibc", "1.38.0-glibc"),
    (".github/actions/tool/action.yml", """runs:
  using: composite
  steps:
    - uses: docker://alpine:3.18
""", "docker", "docker", "alpine", "3.18", "3.20"),
    (".github/workflows/release.yml", f"""jobs:
  release:
    uses: example/tools/.github/workflows/release.yml@v1.2.3
  review:
    steps:
      - uses: example/tools/init@{PIN} # v1.2.3
      - uses: example/tools/analyze@{PIN} # v1.2.3
""", "workflow", "github-tags", "example/tools", "v1.2.3", "v1.3.0"),
)


def reference(root):
    verify(root)
    fixtures = matrix.sources(root)
    data = dict(cases=[(file, source, target) for file, source, *_, target in CASES], fixtures=fixtures)
    result = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        input=json.dumps(data).encode(), check=True, timeout=150, capture_output=True,
    )
    return fixtures, load(result.stdout)


def compare(rows, binary):
    with tempfile.TemporaryDirectory() as work:
        for case, extracted in zip(CASES, rows, strict=True):
            file, source, kind, datasource, name, current, target = case
            first, *held = extracted
            require(first[:5] == [kind, datasource, name, current, None])
            if kind == "workflow":
                require(held == [["action", datasource, name, current, PIN, f"{name}/{sub}@{PIN} # {current}", None]
                                 for sub in ("init", "analyze")])
            else:
                require(not held)
            before, after = first[5:]
            require(source.count(before) == 1 and before.count(current) == 1)
            require(after == before.replace(current, target))
            expected = source.replace(before, after)
            config = "{versioning:'docker'}" if datasource == "docker" else "{}"
            inputs = dict(config=config, files={file: source}, releases={datasource + ":" + name: [target]})

            if datasource == "github-tags":
                inputs["config"] = "{packageRules:[{matchCurrentAge:'>= 1 day',groupName:'existing'}]}"
                inputs["time"] = dict(now=1700000000, published={
                    datasource + ":" + name: {current: 1700000000 - 86400, target: 1700000000}
                })

            def invoke(*args):
                proc = subprocess.run([binary, *args], input=json.dumps(inputs).encode(),
                                      cwd=work, env={}, timeout=30, check=True, capture_output=True)
                return json.loads(proc.stdout)

            dep = dict(manager="github-actions", file=file, datasource=datasource, name=name, current=current)
            require(invoke("extract") == [dep])
            plan = invoke("plan")
            require(not plan["warnings"] and plan["dependencies"] == 1)
            group, = plan["groups"]
            if datasource == "github-tags":
                require(group["name"] == "existing")
            job, = group["jobs"]
            require(job["updates"] == [dict(dep=dep, next=target)])
            inputs["files"] = invoke("patch", group["name"])
            require(inputs["files"] == {file: expected})
            require(invoke("extract") == [dict(dep, current=target)])
            again = invoke("plan")
            require(not again["warnings"] and not again["groups"] and again["dependencies"] == 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True)
        fixtures, report = reference(args.root)
        compare(report["rows"], binary)
        summary = matrix.compare(binary, fixtures, report["inventory"])
        print(json.dumps(dict(revision=REVISION, exact_edits=len(CASES), unchanged_pins=2, **summary),
                         sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Action manifest reference verification failed")


if __name__ == "__main__":
    main()
