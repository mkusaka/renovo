#!/usr/bin/env python3
"""Compare npm maintenance proposals only. Never execute a manifest or lock file."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify
from maintenance_oracle import BEST, DISABLED, PUBLIC, ROOT, WEEKLY
from public_corpus import read_files

LOCKS = {"package-lock.json": "npmLock", "pnpm-lock.yaml": "pnpmLockFile", "yarn.lock": "yarnLock"}
PROBE = """
import {readFileSync} from 'node:fs';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {flattenUpdates} from './lib/workers/repository/updates/flatten.ts';
const results=[];
for (const {profile,manifest,locks} of JSON.parse(readFileSync(0,'utf8'))) {
  const resolved=await resolveConfigPresets(profile);
  const config=mergeChildConfig({...getConfig(),semanticCommits:'disabled'},resolved.config);
  const packageFile='package.json';
  const file=extractPackageJson(manifest,packageFile);
  if (!file?.deps?.length) throw Error('Expected package dependencies');
  for (const dep of file.deps) dep.updates=[];
  Object.assign(file.managerData,locks);
  const updates=await flattenUpdates(config,{npm:[{...file,packageFile}]});
  if (updates.length>1 || updates.some(u=>u.updateType!=='lockFileMaintenance')) throw Error();
  results.push(updates.length===1);
}
console.log(JSON.stringify({results}));
"""


def cases(public):
    manifest = {"dependencies": {"demo": "1.2.3"}}
    for preset, locknames, extra, target in (
        (WEEKLY, [], {}, "missing_lock"),
        (WEEKLY, ["package-lock.json"], {}, "npm"),
        (DISABLED, ["package-lock.json"], {}, "npm"),
        (WEEKLY, ["yarn.lock", "package-lock.json"], {}, "multiple_locks"),
        (WEEKLY, ["yarn.lock"], {"packageManager": "pnpm@10.3.0"}, "manager_conflict"),
        (BEST, ["pnpm-lock.yaml"], {"workspaces": ["apps/*"]}, "workspace"),
    ):
        profile = {"extends": [preset]}
        files = {"package.json": json.dumps(manifest | extra), **dict.fromkeys(locknames, "fixture")}
        yield profile, json.dumps(profile), files, target
    corpus = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    for name, (presets, _) in PUBLIC.items():
        profile = {"extends": presets}
        if public:
            source = read_files(public / name, corpus[name]["files"])
            config = source["renovate.json5"]
            files = {key: value for key, value in source.items() if key in LOCKS or key == "package.json"}
        else:
            config = json.dumps(profile)
            files = {"package.json": json.dumps(manifest)}
            files.update({key: "fixture" for key in corpus[name]["files"] if key in LOCKS})
        yield profile, config, files, "pnpm" if name == "pi-speed-mode" else "yarn"


def compare(root, binary, public):
    verify(root)
    samples = list(cases(public))
    rows = []
    for profile, _, files, _ in samples:
        # No custom manager expressions, scripts, lock contents or registry settings.
        manifest = load(files["package.json"].encode())
        keys = ("name", "version", "dependencies", "devDependencies", "packageManager", "workspaces")
        rows.append(dict(profile=profile, manifest={k: manifest[k] for k in keys if k in manifest},
                         locks={field: key for key, field in LOCKS.items() if key in files}))

    probe = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(rows).encode(), capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    results = load(probe.stdout)["results"]
    require(results == [True, True, False, True, True, True, True, True])
    for intent, (_, config, files, target) in zip(results, samples, strict=True):
        payload = json.dumps({"schema": 1, "config": config, "files": files}).encode()
        for now, state in [(1704067200, "inside_window"), (1704081600, "outside_window")]:
            proc = subprocess.run([binary, "inspect-maintenance-targets", str(now)], input=payload,
                                  env={}, capture_output=True, timeout=15, check=True)
            require(not proc.stderr and load(proc.stdout) == {
                "maintenance_window": state if intent else "disabled",
                "npm_maintenance_intent": intent, "inventory": target,
            })
    return dict(revision=REVISION, public_configs=len(PUBLIC) if public else 0,
                upstream_proposals=sum(results), cases=len(samples), checks=2*len(samples), different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    parser.add_argument("--public", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary, args.public), sort_keys=True))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        sys.exit("Maintenance target check failed or unavailable")
