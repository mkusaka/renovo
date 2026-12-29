"""Compare exact package manager updates with pinned npm extraction and replacement."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

from compare import REVISION, load, require
from groups_oracle import verify

FILE = "package.json"
TOOLS = (
    ("npm", 10, "npm"),
    ("pnpm", 9, "pnpm"),
    ("yarn", 0, "yarn"),
    ("yarn", 1, "yarn"),
    ("yarn", 4, "@yarnpkg/cli-dist"),
    ("bun", 1, "bun"),
)
PROBE = """
import {readFileSync} from 'node:fs';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import npm from './lib/modules/versioning/npm/index.ts';
const results = [];
for (const {files,config,releases} of JSON.parse(readFileSync(0,'utf8'))) {
  const packageFile = 'package.json';
  const fileContent = files[packageFile];
  const deps = extractPackageJson(JSON.parse(fileContent),packageFile).deps;
  if (deps.length !== 1) throw Error('Expected one declaration');
  const [dep] = deps;
  normalizeDepNames(dep);
  if (dep.skipReason || dep.datasource !== 'npm') throw Error('Expected an npm tool');
  const {depName,packageName,depType,currentValue} = dep;
  const policy = await applyPackageRules({...JSON.parse(config),...dep,manager:'npm',packageFile});
  const [currentVersion,newVersion] = releases['npm:' + packageName];
  const newValue = npm.getNewValue({currentValue,currentVersion,newVersion,rangeStrategy:policy.rangeStrategy});
  const content = updateDependency({fileContent,packageFile,upgrade:{...dep,newValue,newVersion}});
  results.push({depName,packageName,depType,currentValue,newValue,content,groupName:policy.groupName});
}
console.log(JSON.stringify({results}));
"""


def manifest(name, current, nested):
    body = dict(description="tool 1.1.2")
    if nested:
        body["devEngines"] = {"packageManager": dict(name=name, version=current, onFail="warn")}
    else:
        body["packageManager"] = f"{name}@{current}"
    return (json.dumps(body, indent=2) + "\n").replace("\n", "\r\n" if nested else "\n")


def fixture(name, major, package, nested):
    current, target = f"{major}.1.2", f"{major}.1.3"
    kind = "devEngines.packageManager" if nested else "packageManager"
    group = "tool " + name
    rule = dict(matchDepNames=[name], matchPackageNames=[package], matchDepTypes=[kind],
                groupName=group)
    releases = {"npm:" + package: [current, target]}
    if name != package:
        releases["npm:" + name] = [current, "99.99.99"]
    data = dict(files={FILE: manifest(name, current, nested)}, releases=releases,
                config=json.dumps(dict(rangeStrategy="bump", packageRules=[rule])))
    expected = dict(depName=name, packageName=package, depType=kind, currentValue=current,
                    newValue=target, content=manifest(name, target, nested), groupName=group)
    return data, expected


def compare(binary, work, data, observed):
    def invoke(*args):
        result = subprocess.run([binary, *args], input=json.dumps(data).encode(), capture_output=True,
                                cwd=work, env={}, check=True, timeout=30)
        return json.loads(result.stdout)

    dep = dict(file=FILE, manager="npm", datasource="npm", name=observed["packageName"],
               current=observed["currentValue"])
    require(invoke("extract") == [dep])
    plan = invoke("plan")
    require(plan["dependencies"] == 1 and not plan["warnings"])
    group, = plan["groups"]
    job, = group["jobs"]
    require(group["name"] == observed["groupName"] and job["manager"] == "npm")
    require(job["updates"] == [dict(dep=dep, next=observed["newValue"])])
    data["files"] = invoke("patch", group["name"])
    require(data["files"] == {FILE: observed["content"]})
    require(invoke("extract") == [dict(dep, current=observed["newValue"])])
    again = invoke("plan")
    require(not again["groups"] and not again["warnings"] and again["dependencies"] == 1)


def replay(root, binary):
    verify(root)
    pairs = [fixture(*tool, nested) for tool in TOOLS for nested in (False, True)]
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps([data for data, _ in pairs]).encode(), capture_output=True,
        check=True, timeout=150,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    results = load(proc.stdout)["results"]
    with tempfile.TemporaryDirectory() as work:
        for (data, expected), observed in zip(pairs, results, strict=True):
            require(expected == observed)
            compare(binary, work, data, observed)
    return dict(revision=REVISION, exact_updates=len(pairs), dev_engines=len(TOOLS))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("Package manager reference verification failed")


if __name__ == "__main__":
    main()
