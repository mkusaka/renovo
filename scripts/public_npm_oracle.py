"""Compare public manifest updates to a pinned, offline Renovate npm manager."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require, unique
from groups_oracle import verify
from public_corpus import read_files

MANIFEST = "package.json"
LOCK = "package-lock.json"
INVENTORY = Path(__file__).resolve().parents[1] / "fixtures/public-npm-graph.json"
PROBE = r"""
import {createHash} from 'node:crypto';
import {getConfig} from './lib/config/defaults.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {PackageLock} from './lib/modules/manager/npm/schema.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {resolveCurrentVersion} from './lib/workers/repository/process/lookup/current.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
import {groupReleasesIntoBuckets} from './lib/workers/repository/process/lookup/bucket.ts';
import {generateUpdate} from './lib/workers/repository/process/lookup/generate.ts';
import npm from './lib/modules/versioning/npm/index.ts';
const reports=[];
const chunks=[];
for await(const chunk of process.stdin)chunks.push(chunk);
for(const files of JSON.parse(Buffer.concat(chunks).toString('utf8'))){
  const file='package.json';
  const body=files[file];
  const deps=extractPackageJson(JSON.parse(body),file).deps.filter(d=>['dependencies','devDependencies'].includes(d.depType));
  const {lockedVersions,lockfileVersion}=PackageLock.parse(files['package-lock.json']);
  if(lockfileVersion!==3)throw Error('Unexpected npm version');
  for(const dep of deps)normalizeDepNames(dep);
  const inputs=deps.map(d=>[d.depType,d.packageName,d.currentValue,lockedVersions[d.packageName]]);
  const result={inputs};
  for(const mode of ['auto','bump']){
    for(const floor of [false,true]){
      let fileContent=body;
      const changes=[];
      for(const dep of deps){
        const value=dep.currentValue;
        const lockedVersion=lockedVersions[dep.packageName];
        const versions=[...new Set(floor?[value.replace(/^\^/,''),lockedVersion]:[lockedVersion])];
        const catalog=versions.map(version=>({version}));
        const config={...getConfig(),...dep,manager:'npm',packageFile:file,lockedVersion,rangeStrategy:mode};
        const strategy=resolveRangeStrategy(config);
        const current=resolveCurrentVersion(value,lockedVersion,npm,strategy,lockedVersion,catalog);
        if(!current)throw Error('Missing current version');
        const candidates=filterVersions(config,current,lockedVersion,catalog,npm).filter(r=>npm.isCompatible(r.version,value));
        const buckets=groupReleasesIntoBuckets(config,current,candidates,npm);
        for(const [bucket,items] of Object.entries(buckets)){
          const u=await generateUpdate(config,value,npm,strategy,lockedVersion,bucket,items.at(-1),new Set(versions));
          if(!u.newValue||u.isLockfileUpdate)throw Error('Unexpected update');
          fileContent=updateDependency({fileContent,packageFile:file,upgrade:{...dep,...u}});
          if(!fileContent)throw Error('Missing manifest edit');
          changes.push([dep.packageName,u.newValue]);
        }
      }
      result[mode+(floor?'_both':'_locked')]={changes,digest:createHash('sha256').update(fileContent).digest('hex')};
    }
  }
  reports.push(result);
}
console.log(JSON.stringify(reports));
"""


def capture(root, pairs):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(pairs).encode(), capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"},
    )
    return json.loads(proc.stdout, object_pairs_hook=unique)


def inputs(files, result, mode, locked_only):
    original = files[MANIFEST]
    package = load(original.encode())
    records = load(files[LOCK].encode())["packages"]
    rows = {name: [key, name, value, records["node_modules/" + name]["version"]]
            for key in ("dependencies", "devDependencies") for name, value in package[key].items()}
    require(sorted(result["inputs"]) == sorted(rows.values()))
    releases = {}
    for section, name, current, locked in rows.values():
        floor = current.removeprefix("^")
        releases["npm:" + name] = [locked] if locked_only or floor == locked else [floor, locked]
    rule = dict(matchManagers=["npm"], groupName="combined")
    data = dict(files=files, releases=releases,
                config=json.dumps(dict(rangeStrategy=mode, packageRules=[rule])))

    return data, rows


def compare(binary, files, result, mode, locked_only):
    data, rows = inputs(files, result, mode, locked_only)
    original = files[MANIFEST]

    def run(*args):
        proc = subprocess.run([binary, *args], input=json.dumps(data).encode(), timeout=30,
                              env={}, capture_output=True, check=True)
        require(not proc.stderr)
        return json.loads(proc.stdout, object_pairs_hook=unique)

    deps = run("extract")
    require(len(deps) == len(rows))
    require(all(d["manager"] == d["datasource"] == "npm" and d["file"] == MANIFEST for d in deps))
    require({d["name"]: d["current"] for d in deps} == {n: row[2] for n, row in rows.items()})
    plan = run("plan")
    require(not plan["warnings"] and len(plan["groups"]) <= 1)
    changes, output = {}, original
    if plan["groups"]:
        group, = plan["groups"]
        job, = group["jobs"]
        require(group["name"] == "combined" and job["manager"] == "npm")
        changes = {update["dep"]["name"]: update["next"] for update in job["updates"]}
        require(len(changes) == len(job["updates"]))
        output = run("patch", "combined")[MANIFEST]
    ref = result[mode + ("_locked" if locked_only else "_both")]
    expected = dict(ref["changes"])
    require(len(expected) == len(ref["changes"]))
    delta = sum(expected.get(name) != changes.get(name) for name in set(expected) | set(changes))
    return dict(extracted=len(rows), upstream=len(expected), renovo=len(changes), differences=delta,
                byte_match=hashlib.sha256(output.encode()).hexdigest() == ref["digest"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--root", type=Path, required=True, help="prepared pinned Renovate checkout")
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--locked-only", action="store_true", help="omit the declaration floor from releases")
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True)
        cases = load(INVENTORY.read_bytes())
        require(len(cases) == 4)
        pairs = []
        for name, case in cases.items():
            require(name.isascii() and name.replace("-", "").isalnum())
            require(set(case["files"]) == {MANIFEST, LOCK})
            pairs.append(read_files(args.corpus / name, case["files"]))
        reference = capture(args.root.resolve(strict=True), pairs)
        failed = False
        print("Renovate", REVISION, "installed-only" if args.locked_only else "floor-and-installed")
        for name, files, result in zip(cases, pairs, reference, strict=True):
            for mode in ("auto", "bump"):
                row = compare(binary, files, result, mode, args.locked_only)
                print(name, mode, json.dumps(row, sort_keys=True))
                failed |= row["differences"] != 0 or not row["byte_match"]
        return int(failed)
    except (KeyError, ValueError, TypeError, OSError, subprocess.SubprocessError):
        print("Public npm comparison failed", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
