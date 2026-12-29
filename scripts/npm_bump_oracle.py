"""Replay npm bump against pinned lookupUpdates and a synthetic locked catalog.

The npm release transport is an in-memory stub. No package manager, remote
registry, package scripts or write commands are used. Sibling package-lock.json
selects catalog mode in both Renovo runs. Only one contains a resolved entry.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from groups_oracle import verify
from npm_lock_oracle import query


# Exact pins and lock-only updates use different policies and are out of scope.
# Requirement, catalog, expected targets and whether an in-range release exists.
# Guard the reference too, so a failed lookup cannot establish vacuous parity.
CATALOGS = (
    ("^1.0.0", ["2.0.0"], [], False),
    ("~1.0.0", ["1.1.0"], [], False),
    ("^0.0.1", ["0.0.2"], [], False),
    ("^1.0.0", ["1.0.0", "2.0.0"], ["^2.0.0"], True),
    ("^1.0.0", ["1.3.0", "2.0.0"], ["^2.0.0"], True),
    ("^1.0.0", ["1.3.0", "1.4.0", "2.0.0"], ["^1.4.0", "^2.0.0"], True),
    ("^1.0.0", [], [], False),
    ("~1.2.0", ["1.2.3"], [], True),
    ("^1.0.0", ["1.1.0-beta.1", "2.0.0"], [], False),
)
PROBE = """
import { readFileSync } from 'node:fs';
import { GlobalConfig } from './lib/config/global.ts';
import { getConfig } from './lib/config/defaults.ts';
import { resolveConfigPresets } from './lib/config/presets/index.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
import { getDatasourceFor } from './lib/modules/datasource/common.ts';
import { extractPackageJson } from './lib/modules/manager/npm/extract/common/package-file.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
import { lookupUpdates } from './lib/workers/repository/process/lookup/index.ts';
GlobalConfig.set({localDir:process.cwd()});
import {mock} from 'node:test';
mock.timers.enable({apis:['Date'],now:1700000000000});
const registry = getDatasourceFor('npm');
const reports = [];
for (const row of JSON.parse(readFileSync(0,'utf8'))) {
  const {name,requirement,versions,locked} = row;
  const [dep] = extractPackageJson({dependencies:{[name]:requirement}},'package.json').deps;
  normalizeDepNames(dep);
  if(dep.packageName!==name || dep.currentValue!==requirement || dep.datasource!=='npm')
    throw Error('unexpected extracted requirement');
  let queried=false;
  registry.getReleases = async () => {
    queried=true;
    return {releases:versions.map(version=>({version,releaseTimestamp:row.elapsed===undefined?
        '2023-01-01T00:00:00Z':new Date(Date.now()-1000*(version===locked?row.elapsed:5)).toISOString()}))};
  };
  const policy = row.policy ? (await resolveConfigPresets(row.policy)).config : {};
  const options = await applyPackageRules({...getConfig(),rangeStrategy:'bump',...policy,...dep,
                   manager:'npm', packageFile:'package.json',lockedVersion:locked??undefined});
  const {val,err} = (await lookupUpdates(options)).unwrap();
  if (err || !val || !queried || val.updates.some(u=>u.isLockfileUpdate))
    throw Error('unexpected lookup outcome');
  if (row.elapsed!==undefined) {
    if (val.currentVersion!==locked ||
        val.currentVersionTimestamp!==new Date(Date.now()-row.elapsed*1000).toISOString()) throw Error();
    const p=await applyPackageRules({...options,currentVersionTimestamp:val.currentVersionTimestamp});
    if (p.groupName!==(row.elapsed>=86400?'old':'recent')) throw Error();
  }
  reports.push({name,targets:val.updates.map(u=>u.newValue).sort(),warnings:val.warnings.length,
                skip:val.skipReason??null});
}
console.log(JSON.stringify({reports}));
"""


def cases():
    for index, (requirement, versions, targets, matches) in enumerate(CATALOGS):
        for resolved in (False, True):
            name = f"catalog-{index}-{int(resolved)}"
            row = dict(name=name, requirement=requirement, versions=versions,
                       locked=requirement[1:] if resolved else None)
            reason = "invalid-value" if versions and not matches and not resolved else None
            yield row, dict(name=name, targets=targets, warnings=int(not versions), skip=reason)


    # Keep the catalog and direct requirement fixed. The preset must
    # suppress only the matching package's in-range bump.
    for name, selector, targets in [
        ("hold-kit", "hold-kit", ["^2.0.0"]),
        ("hold-kit-addon", "hold-kit", ["^1.4.0", "^2.0.0"]),
        ("@org/scoped", "@org/scoped", ["^2.0.0"]),
        ("@org/sibling", "@org/scoped", ["^1.4.0", "^2.0.0"]),
    ]:
        row = dict(name=name, requirement="^1.0.0", versions=["1.3.0", "1.4.0", "2.0.0"],
                   locked="1.3.0", policy={"extends": [f":doNotPinPackage({selector})"]})
        yield row, dict(name=name, targets=targets, warnings=0, skip=None)


    for index, prefix in enumerate(("^", "~")):
        for elapsed in [86399, 86400]:
            name = f"age-{index}-{elapsed}"
            row = dict(name=name, requirement=prefix + "1.0.0", versions=["1.0.0", "1.0.2", "1.0.4"],
                       locked="1.0.2", elapsed=elapsed, policy={
                           "groupName": "recent",
                           "packageRules": [{"matchCurrentAge": ">= 1 day", "groupName": "old"}],
                       })
            yield row, dict(name=name, targets=[prefix + "1.0.4"], warnings=0, skip=None)


def reference(root, rows):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps([row for row, _ in rows]).encode(),
        capture_output=True, timeout=180, check=True,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    reports = load(proc.stdout)["reports"]
    require(reports == [expected for _, expected in rows])
    return reports


def native(binary, row):
    name = row["name"]
    package = {"name": "fixture", "private": True, "dependencies": {name: row["requirement"]}}
    packages = {"": package}
    if row["locked"] is not None:
        packages["node_modules/" + name] = {"version": row["locked"]}
    lock = {"name": "fixture", "lockfileVersion": 3, "packages": packages}
    policy = {"npm": {"rangeStrategy": "bump"}, **row.get("policy", {})}
    snapshot = dict(config=json.dumps(policy),
                    files={"package.json": json.dumps(package), "package-lock.json": json.dumps(lock)},
                    releases={"npm:" + name: row["versions"]})
    if "elapsed" in row:
        data = query(dict(**row, section="dependencies", releases=row["versions"]))
        snapshot["files"] = {"package.json": data["manifest"], "package-lock.json": data["lock"]}
        snapshot["time"] = dict(now=1700000000, published={"npm:" + name: {
            version: 1700000000 - (row["elapsed"] if version == row["locked"] else 5)
            for version in row["versions"]
        }})
    result = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(), env={},
                            check=True, capture_output=True, timeout=20)
    planned = load(result.stdout)
    require(not result.stderr and planned["schema"] == 1 and planned["dependencies"] == 1)
    require(planned["warnings"] == ([] if row["versions"] else [f"npm:{name}: missing releases"]))
    targets = []
    for group in planned["groups"]:
        if "elapsed" in row:
            require(group["name"] == ("old" if row["elapsed"] >= 86400 else "recent"))
        job, = group["jobs"]
        update, = job["updates"]
        require(job["manager"] == "npm" and update["dep"] == {
            "manager": "npm", "file": "package.json", "datasource": "npm",
            "name": name, "current": row["requirement"],
        })
        targets.append(update["next"])
    return sorted(targets), len(planned["warnings"])


def compare(root, binary):
    rows = list(cases())
    reports = reference(root, rows)
    for (row, _), report in zip(rows, reports, strict=True):
        require(native(binary, row) == (report["targets"], report["warnings"]))
    return dict(revision=REVISION, cases=len(rows), manifest_updates=sum(len(r["targets"]) for r in reports),
                empty_warnings=sum(r["warnings"] for r in reports),
                upstream_invalid_values=sum(r["skip"] == "invalid-value" for r in reports), different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary.resolve(strict=True))))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(1, "Locked npm bump comparison unavailable or mismatched\n")
