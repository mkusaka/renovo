"""Compare offline setup-node, setup-go and setup-python runtime inputs."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from compare import REVISION, load, require
from groups_oracle import verify

FILE = ".github/workflows/runtime.yml"
CASES = (
    ("node", "23.7.0", "23.7.0", "23.8.0-1", "23.8.0"),
    ("node", "20.0.0", "20.0.0", "20.11.0-1", "20.11.0"),
    ("node", "20", "20.11.0", "22.15.0", "22"),
    ("go", "1.23", "1.23.0", "1.24.1-123", "1.24"),
    ("go", "1.23", "1.23.0", "1.23.4", "1.23"),
    ("python", "3.11.4", "3.11.4", "3.11.9-2", "3.11.9"),
    ("python", "3.12", "3.12.1", "3.12.8-10", "3.12"),
)
PROBE = """
import {readFileSync} from 'node:fs';
import {extractPackageFile} from './lib/modules/manager/github-actions/extract.ts';
import {actionsLockFile} from './lib/modules/manager/github-actions/common.ts';
import * as memory from './lib/util/cache/memory/index.ts';
import {buildCacheKey} from './lib/util/cache/package/key.ts';
import npm from './lib/modules/versioning/npm/index.ts';
import node from './lib/modules/versioning/node/index.ts';
memory.init();
memory.set(buildCacheKey('github-actions', actionsLockFile), Promise.resolve({type:'missing'}));
const rows = [];
for (const [file,source,currentVersion,tag] of JSON.parse(readFileSync(0,'utf8'))) {
  const {deps} = await extractPackageFile(source,file,{});
  if (deps.length !== 2 || deps.some(dep => dep.skipReason)) throw Error('Expected action and input');
  const [action,input] = deps;
  const {depName,datasource,packageName,versioning,extractVersion,currentValue,depType} = input;
  const newVersion = new RegExp(extractVersion).exec(tag).groups.version;
  const api = {node,npm}[versioning];
  const next = api.getNewValue({currentValue,currentVersion,newVersion,rangeStrategy:'replace'});
  rows.push([action.depName,action.datasource,action.currentValue,depName,datasource,packageName,
             depType,currentValue,newVersion,next,action.packageName ?? action.depName]);
}
console.log(JSON.stringify({rows}));
"""


# Exact setup-node URL and input from the pinned manager extractor test.
def workflow(runtime, value):
    if runtime == "node" and value.startswith("23."):
        return f"""jobs:
  build:
    steps:
      - uses: https://github.com/actions/setup-node@v4.4.0
        with:
          node-version: '{value}'
"""
    return f"""jobs:
  test:
    steps:
      - uses: actions/setup-{runtime}@v5
        with:
          {runtime}-version: '{value}' # retain
"""


def reference(root):
    verify(root)
    data = [(FILE, workflow(name, value), current, target) for name, value, current, target, _ in CASES]
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        input=json.dumps(data).encode(), check=True, timeout=150, capture_output=True,
    )
    return load(proc.stdout)["rows"]


def compare(rows, binary):
    with tempfile.TemporaryDirectory() as work:
        for row, (name, label, current, target, expected) in zip(rows, CASES, strict=True):
            action_name = f"actions/setup-{name}"
            package = f"actions/{name}-versions"
            qualified = "https://github.com/" in workflow(name, label)
            display = "https://github.com/" + action_name if qualified else action_name
            tag = "v4.4.0" if qualified else "v5"
            require(row == [display, "github-tags", tag, name, "github-releases", package,
                            "uses-with", label, target.split("-")[0], expected, action_name])
            releases = {"github-tags:" + action_name: [tag], "github-releases:" + package: [current, target]}
            inputs = dict(files={FILE: workflow(name, label)}, config="{versioning:'loose'}", releases=releases)

            def invoke(*args):
                proc = subprocess.run([binary, *args], input=json.dumps(inputs).encode(), env={}, cwd=work,
                                      timeout=30, check=True, capture_output=True)
                return json.loads(proc.stdout)

            action = dict(manager="github-actions", file=FILE, name=action_name, datasource=row[1], current=row[2])
            runtime = dict(action, name=package, datasource=row[4], current=label)
            require(invoke("extract") == [action, runtime])
            plan = invoke("plan")
            require(plan["dependencies"] == 2 and not plan["warnings"])
            if label == expected:
                require(not plan["groups"])
                continue
            group, = plan["groups"]
            job, = group["jobs"]
            require(job["updates"] == [dict(dep=runtime, next=expected)])
            inputs["files"] = invoke("patch", group["name"])
            require(inputs["files"] == {FILE: workflow(name, expected)})
            require(invoke("extract") == [action, dict(runtime, current=expected)])
            again = invoke("plan")
            require(not again["groups"] and not again["warnings"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        compare(reference(args.root), args.binary.resolve(strict=True))
        print(json.dumps(dict(revision=REVISION, runtime_edits=5, same_line=2, qualified_actions=1), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Workflow runtime input comparison failed")


if __name__ == "__main__":
    main()
