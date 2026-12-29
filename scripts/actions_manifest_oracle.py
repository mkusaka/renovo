"""Offline reference for composite actions, Docker actions and reusable workflows."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from compare import REVISION, load, require
from groups_oracle import verify

PROBE = """
import {readFileSync} from 'node:fs';
import {extractPackageFile} from './lib/modules/manager/github-actions/extract.ts';
import {actionsLockFile} from './lib/modules/manager/github-actions/common.ts';
import * as memory from './lib/util/cache/memory/index.ts';
import {buildCacheKey} from './lib/util/cache/package/key.ts';
import {compile} from './lib/util/template/index.ts';
memory.init();
memory.set(buildCacheKey('github-actions', actionsLockFile), Promise.resolve({type:'missing'}));
const rows = [];
for (const [file,source,newValue] of JSON.parse(readFileSync(0,'utf8'))) {
  const {deps} = await extractPackageFile(source,file,{});
  rows.push(deps.map(dep => {
    if (dep.skipReason) throw Error('Unexpected skipped dependency');
    const {depType,datasource,depName,packageName,currentValue,currentDigest,replaceString} = dep;
    const after = currentDigest ? null : compile(dep.autoReplaceStringTemplate,{...dep,newValue});
    return [depType,datasource,packageName ?? depName,currentValue,currentDigest ?? null,replaceString,after];
  }));
}
console.log(JSON.stringify({rows}));
"""

PIN = "a1" * 20
CASES = (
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
    data = [(file, source, target) for file, source, *_, target in CASES]
    result = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        input=json.dumps(data).encode(), check=True, timeout=150, capture_output=True,
    )
    return load(result.stdout)["rows"]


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

            def invoke(*args):
                proc = subprocess.run([binary, *args], input=json.dumps(inputs).encode(),
                                      cwd=work, env={}, timeout=30, check=True, capture_output=True)
                return json.loads(proc.stdout)

            dep = dict(manager="github-actions", file=file, datasource=datasource, name=name, current=current)
            require(invoke("extract") == [dep])
            plan = invoke("plan")
            require(not plan["warnings"] and plan["dependencies"] == 1)
            group, = plan["groups"]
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
        compare(reference(args.root), args.binary.resolve(strict=True))
        print(json.dumps(dict(revision=REVISION, exact_edits=len(CASES), unchanged_pins=2), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Action manifest reference verification failed")


if __name__ == "__main__":
    main()
