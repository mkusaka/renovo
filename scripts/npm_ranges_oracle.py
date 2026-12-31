#!/usr/bin/env python3
"""Capture Renovate npm range selection with a synthetic, offline release catalog."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify


ROOT = Path(__file__).resolve().parents[1] / "fixtures/npm-ranges"
CASES = ROOT / "cases.json"
REFERENCE = ROOT / "selection.reference.json"
DIGEST = "d27cae9ee2efb904dea3bd16d6acb5c8bda30e277f71d84aa7972b44d13808e1"
MODES = ("default", "auto", "replace", "bump")
PROBE = """
import { readFileSync } from 'node:fs';
import { getConfig } from './lib/config/defaults.ts';
import { extractPackageJson } from './lib/modules/manager/npm/extract/common/package-file.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
import { resolveRangeStrategy } from './lib/workers/repository/process/lookup/range-strategy.ts';
import { resolveCurrentVersion } from './lib/workers/repository/process/lookup/current.ts';
import { filterVersions } from './lib/workers/repository/process/lookup/filter.ts';
import { groupReleasesIntoBuckets } from './lib/workers/repository/process/lookup/bucket.ts';
import { generateUpdate } from './lib/workers/repository/process/lookup/generate.ts';
import npm from './lib/modules/versioning/npm/index.ts';
const {cases}=JSON.parse(readFileSync(0,'utf8'));
const results={};
for (const row of cases) {
  const {section, requirement, locked, releases, name}=row;
  const [dep]=extractPackageJson({[section]:{[name]:requirement}},'package.json').deps;
  normalizeDepNames(dep);
  if(dep.depType!==section || dep.currentValue!==requirement || dep.packageName!==name) throw Error('Extraction mismatch');
  const catalog=releases.map(version=>({version}));
  const latest=releases.at(-1);
  const outcome={};
  for (const mode of ['default','auto','replace','bump']) {
    const config={...getConfig(),...dep,manager:'npm',packageFile:'package.json',lockedVersion:locked??undefined};
    if(mode!=='default') config.rangeStrategy=mode;
    const strategy=resolveRangeStrategy(config);
    const current=resolveCurrentVersion(requirement,config.lockedVersion,npm,strategy,latest,catalog);
    if(!current) throw Error('No current release');
    const candidates=filterVersions(config,current,latest,catalog,npm).filter(r=>npm.isCompatible(r.version,requirement));
    const buckets=groupReleasesIntoBuckets(config,current,candidates,npm);
    const updates=[];
    for(const [bucket,items] of Object.entries(buckets)){
      const release=items.at(-1);
      const u=await generateUpdate(config,requirement,npm,strategy,locked??current,bucket,release,new Set(releases));
      updates.push({candidate:u.newVersion,requirement:u.newValue,lockOnly:!!u.isLockfileUpdate});
    }
    outcome[mode]={strategy,current,updates};
  }
  results[name]=outcome;
}
console.log(JSON.stringify({results}));
"""


def cases(data):
    require(hashlib.sha256(data).hexdigest() == DIGEST)
    return load(data)["cases"]


def capture(root, data):
    cases(data)
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=data, capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    report = load(proc.stdout)
    report.update(revision=REVISION, cases_sha256=DIGEST)
    return report


def validate(data, report):
    rows = cases(data)
    require(report["revision"] == REVISION and report["cases_sha256"] == DIGEST)
    results = report["results"]
    require(set(results) == {row["name"] for row in rows})
    for row in rows:
        outcome = results[row["name"]]
        require(set(outcome) == set(MODES) and outcome["default"] == outcome["auto"])
        for mode, choice in outcome.items():
            strategy = mode
            if mode in ("default", "auto"):
                strategy = "widen" if row["section"] == "peerDependencies" else "update-lockfile"
            require(choice["strategy"] == strategy and choice["current"] in row["releases"])
            require(isinstance(choice["updates"], list) and len(choice["updates"]) <= 1)
            for update in choice["updates"]:
                require(update["candidate"] in row["releases"])
                require(isinstance(update["requirement"], str) and update["requirement"])
                require(type(update["lockOnly"]) is bool)
                require(update["lockOnly"] == (update["requirement"] == row["requirement"]))
                if update["lockOnly"]:
                    require(strategy == "update-lockfile" and row["locked"] == choice["current"])
    return rows


def snapshot(rows, mode):
    require(mode in MODES)
    sections, releases = {}, {}
    for row in rows:
        sections.setdefault(row["section"], {})[row["name"]] = row["requirement"]
        releases["npm:" + row["name"]] = row["releases"]
    files = {"package.json": json.dumps(sections)}
    if mode == "bump" and any(row["locked"] for row in rows):
        # Keep catalog semantics local to the sibling manifest. These
        # synthetic entries describe selection inputs, not graph approval.
        require(all(row["locked"] for row in rows))
        packages = {"": sections}
        for row in rows:
            name, version = row["name"], row["locked"]
            require(version in row["releases"])
            # Synthetic provenance for graph inspection only. No registry
            # downloads, archive approval or package execution takes place.
            identity = f"{name}@{version}".encode()
            integrity = base64.b64encode(hashlib.sha512(identity).digest()).decode()
            packages["node_modules/" + name] = {
                "version": version,
                "resolved": f"https://registry.npmjs.org/{name}/-/{name}-{version}.tgz",
                "integrity": "sha512-" + integrity,
            }
            if row["section"] == "devDependencies":
                packages["node_modules/" + name]["dev"] = True
        files["package-lock.json"] = json.dumps({
            "lockfileVersion": 3, "requires": True, "packages": packages,
        })
    return json.dumps({
        "files": files,
        "config": json.dumps({} if mode == "default" else {"rangeStrategy": mode}),
        "releases": releases,
    }).encode()


def manifest_updates(results, mode):
    return {name: update["requirement"] for name, choices in results.items()
            for update in choices[mode]["updates"] if not update["lockOnly"]}


def planned(rows, mode, binary):
    if mode == "explicit-npm":
        request = load(snapshot(rows, "default"))
        request["config"] = json.dumps({"versioning": "npm"})
        payload = json.dumps(request).encode()
    elif mode == "migrated":
        migration = subprocess.run([binary, "migrate", "--npm-auto"], input=b"{}", env={},
                                   capture_output=True, timeout=30, check=True)
        require(not migration.stderr and load(migration.stdout) == {"npm": {"rangeStrategy": "auto"}})
        request = load(snapshot(rows, "default"))
        request["config"] = migration.stdout.decode()
        payload = json.dumps(request).encode()
    elif mode == "projected-default":
        payload = snapshot(rows, "default")
    else:
        payload = snapshot(rows, mode)
    if mode == "bump" and rows[0]["locked"]:
        files = load(payload)["files"]
        envelope = {"schema": 1, "manifest": files["package.json"], "lock": files["package-lock.json"]}
        audit = subprocess.run([binary, "verify-npm-graph"], env={}, input=json.dumps(envelope).encode(),
                               capture_output=True, timeout=30, check=True)
        require(not audit.stderr and load(audit.stdout) == {
            "schema": 1, "records": len(rows), "direct": len(rows), "edges": 0,
        })
    command = "plan-renovate-defaults" if mode == "projected-default" else "plan"
    proc = subprocess.run([binary, command], input=payload, env={},
                          capture_output=True, timeout=30, check=True)
    report = load(proc.stdout)
    if mode == "projected-default":
        require(report["scope"] == "npm_auto_and_release_age_buffer")
    require(not proc.stderr and report["dependencies"] == len(rows))
    groups, warnings = normalize(report, reference=False)
    require(not warnings)
    current = {row["name"]: row["requirement"] for row in rows}
    changes = {}
    for (_, updates), count in groups.items():
        require(count == 1)
        for manager, datasource, name, value, file, target in updates:
            require((manager, datasource, file) == ("npm", "npm", "package.json"))
            require(name not in changes and current[name] == value)
            changes[name] = target
    return changes


def replay(data, report, binary, modes):
    all_rows = validate(data, report)
    failed = False
    for mode in modes:
        rows = all_rows
        selected = {r["name"]: report["results"][r["name"]] for r in rows}
        reference_mode = "default" if mode in ("migrated", "explicit-npm", "projected-default") else mode
        expected = manifest_updates(selected, reference_mode)
        # A sibling lock selects catalog mode for the whole manifest.
        # Do not apply it to examples for which upstream had no locked input.
        if mode == "bump":
            actual = {}
            for locked in (True, False):
                subset = [row for row in rows if bool(row["locked"]) == locked]
                if subset:
                    actual.update(planned(subset, mode, binary))
        else:
            actual = planned(rows, mode, binary)
        differences = [row["name"] for row in rows
                       if expected.get(row["name"]) != actual.get(row["name"])]
        locks = sum(u["lockOnly"] for r in selected.values() for u in r[reference_mode]["updates"])
        print(f"{mode}: cases={len(rows)} upstream_lock_only={locks} manifest_differences={len(differences)}")
        if differences:
            print("Different cases:", ", ".join(differences))
            failed = True
    return int(failed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--capture", type=Path, help="Prepared pinned Renovate root")
    source.add_argument("--reference", type=Path, default=REFERENCE)
    parser.add_argument("--binary", default="target/debug/renovo")
    parser.add_argument("--mode", choices=(*MODES, "migrated", "explicit-npm", "projected-default"), action="append",
                        help="Modes to replay (default comparison covers auto, replace and migrated defaults)")
    args = parser.parse_args()
    try:
        data = CASES.read_bytes()
        if args.capture:
            report = capture(args.capture.resolve(), data)
            validate(data, report)
            print(json.dumps(report, indent=2))
            return 0
        return replay(data, load(args.reference.read_bytes()), args.binary,
                      args.mode or ("auto", "replace", "migrated", "explicit-npm", "projected-default"))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.SubprocessError):
        print("Invalid npm range capture or comparison failed.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
