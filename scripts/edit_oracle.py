#!/usr/bin/env python3
"""Check both branch membership and exact npm and Cargo edits against pinned Renovate."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import REVISION, compare, load, normalize, require
from groups_oracle import verify

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures/edits"
SNAPSHOT = FIXTURES / "mixed.snapshot.json"
REFERENCE = FIXTURES / "mixed.reference.json"
PROBE = """
import { readFileSync } from 'node:fs';
import { GlobalConfig } from './lib/config/global.ts';
import { getConfig } from './lib/config/defaults.ts';
import { mergeChildConfig } from './lib/config/utils.ts';
import { doAutoReplace } from './lib/workers/repository/update/branch/auto-replace.ts';
import { extractPackageJson } from './lib/modules/manager/npm/extract/common/package-file.ts';
import { updateDependency } from './lib/modules/manager/npm/update/dependency/index.ts';
import { extractPackageFile } from './lib/modules/manager/cargo/extract.ts';
import { branchifyUpgrades } from './lib/workers/repository/updates/branchify.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {files, releases, config} = JSON.parse(readFileSync(0, 'utf8'));
const edits = {}, packageFiles = {};
for (const [manager, packageFile] of [['npm','package.json'],['cargo','Cargo.toml']]) {
  let fileContent = files[packageFile];
  const extracted = manager === 'npm'
    ? extractPackageJson(JSON.parse(fileContent), packageFile)
    : await extractPackageFile(fileContent, packageFile);
  if (extracted.deps.length !== 2) throw Error('Unexpected dependency count');
  for (const [depIndex, dep] of extracted.deps.entries()) {
    normalizeDepNames(dep);
    const versions = releases[dep.datasource+':'+dep.depName];
    if (!['1.0.0', '=1.0.0', '^1.0.0'].includes(dep.currentValue)
      || versions.length !== 1 || versions[0] !== '1.1.0') throw Error('Unexpected release');
    const newValue = dep.currentValue.replace('1.0.0', versions[0]);
    const update = {newValue, newVersion:versions[0], newMajor:1, newMinor:1, updateType:'minor'};
    const upgrade = {...dep, manager, depIndex, packageFile, ...update};
    const result = manager === 'npm'
      ? updateDependency({fileContent, packageFile, upgrade})
      : await doAutoReplace(upgrade, fileContent, false);
    if (typeof result !== 'string' || result === fileContent) throw Error('No edit');
    fileContent = result;
    dep.updates = [update];
  }
  edits[packageFile] = fileContent;
  packageFiles[manager] = [{...extracted, packageFile}];
}
const options = mergeChildConfig(
  {...getConfig(), errors: [], warnings: [], semanticCommits: 'disabled'}, JSON.parse(config));
const report = await branchifyUpgrades(options, packageFiles);
if (report.errors.length || report.warnings.length) throw Error('Unexpected diagnostics');
const groups = report.branches.map(branch => ({
  name: branch.groupName,
  updates: branch.upgrades.map(u => ({
    dep: {manager: u.manager, datasource: u.datasource, name: u.depName,
          current: u.currentValue, file: u.packageFile},
    next: u.newValue
  }))
}));
console.log(JSON.stringify({edits, groups, warnings:report.warnings}));
"""


def validate(data, reference):
    require(reference["revision"] == REVISION)
    require(reference["snapshot_sha256"] == hashlib.sha256(data).hexdigest())
    groups, warnings = normalize(reference, reference=True)
    require(not warnings and groups.total() == 1)
    name, updates = next(iter(groups))
    require(name == "edits" and len(updates) == 4)
    original = load(data)["files"]
    require(set(reference["edits"]) == set(original) == {"Cargo.toml", "package.json"})
    for file, contents in reference["edits"].items():
        require(isinstance(contents, str) and contents and contents != original[file])


def capture(root, data):
    verify(root)
    fixture = load(data)
    require(load(fixture["config"]) == {"groupName": "edits"})
    # Cargo's upstream updater writes and re-extracts the candidate file.
    # Its only permitted write destination is this disposable synthetic project.
    with TemporaryDirectory() as scratch:
        cargo = Path(scratch, "Cargo.toml")
        cargo.write_bytes(fixture["files"]["Cargo.toml"].encode())
        proc = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={scratch}",
             f"--allow-fs-write={scratch}", "--input-type=module", "-e", PROBE],
            input=data, cwd=root, capture_output=True, check=True, timeout=300,
            env={"PATH": os.environ["PATH"], "HOME": scratch,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        )
        result = load(proc.stdout)
        require(cargo.read_bytes() == result["edits"]["Cargo.toml"].encode())
    result.update(schema=1, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest())
    validate(data, result)
    return result


def edit_differences(expected, actual):
    return sum(k not in expected or k not in actual or expected[k] != actual[k]
               for k in set(expected) | set(actual))


def check(data, reference, binary):
    validate(data, reference)
    differences = compare(data, reference, binary)
    proc = subprocess.run([binary, "patch", "edits"], env={}, input=data, capture_output=True,
                          check=True, timeout=60)
    actual = load(proc.stdout)
    expected = reference["edits"]
    changed = edit_differences(expected, actual)
    print(f"edits: different={changed}")
    return int(bool(differences or changed))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path, help="Prepared pinned Renovate root, emit JSON")
    parser.add_argument("--binary", default="target/debug/renovo")
    parser.add_argument("--reference", type=Path, default=REFERENCE)
    args = parser.parse_args()
    try:
        data = SNAPSHOT.read_bytes()
        if args.capture:
            print(json.dumps(capture(args.capture.resolve(), data), indent=2))
            return 0
        return check(data, load(args.reference.read_bytes()), args.binary)
    except (ValueError, TypeError, OSError, KeyError, subprocess.SubprocessError):
        print("Invalid edit capture or comparison failed.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
