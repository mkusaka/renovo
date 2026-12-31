#!/usr/bin/env python3
"""Compare the supported canonical stable subset of pinned same-major lookup."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tarfile
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from groups_oracle import verify

CASES = (
    ("1.2.3", ["1.2.3", "1.2.4", "1.3.0", "2.0.0", "2.1.0", "3.0.0"], "3.0.0"),
    ("1.2.3", ["1.2.4", "1.3.0"], None),
    ("1.2.3", ["2.0.0"], "2.0.0"),
    ("0.2.3", ["0.2.4", "0.3.0", "1.0.0"], None),
    ("1.2.3", [], None),
    ("v1.2.3", ["v1.3.0", "v2.0.0"], "v2.0.0"),
    ("1.2.3", ["1.1.0", "2.3.0", "2.3.1"], "2.3.1"),
)

PROBE = """
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
await init();
GlobalConfig.set({localDir:process.env.HOME});
const registry=getDatasourceFor('npm');
const result=[];
for (const [current,releases] of JSON.parse(readFileSync(0,'utf8'))) {
  reset();
  let lookups=0;
  registry.getReleases=async()=> {
    lookups++;
    return {releases:releases.map(version=>({version}))};
  };
  const config={...getConfig(),manager:'npm',datasource:'npm',
      packageName:'fixture',depName:'fixture',currentValue:current,
      versioning:'same-major',pinDigests:false};
  const {val,err}=(await lookupUpdates(config)).unwrap();
  if(err||!val||lookups!==1||val.skipReason||val.updates.length>1)
    throw Error('unexpected same-major lookup result');
  result.push([val.updates.map(u=>[u.newValue,u.updateType]),val.warnings.length]);
}
console.log(JSON.stringify({rows:result}));
"""


def capture(root):
    verify(root)
    with TemporaryDirectory() as home:
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            env={"PATH": os.environ["PATH"], "HOME": home, "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"},
            input=json.dumps([[current, versions] for current, versions, _ in CASES]).encode(),
            capture_output=True, check=True, timeout=120,
        )
    expected = [[[[target, "major"]] if target else [], int(not versions)]
                for _, versions, target in CASES]
    require(load(result.stdout) == {"rows": expected})
    return len(expected)


def replay(binary):
    for current, versions, target in CASES:
        snapshot = dict(config="{versioning:'same-major'}",
                        files={"package.json": json.dumps({"dependencies": {"fixture": current}})},
                        releases={"npm:fixture": versions})
        proc = subprocess.run([binary, "plan-evidence"], env={}, input=json.dumps(snapshot).encode(),
                              capture_output=True, check=True, timeout=30)
        require(not proc.stderr)
        result = load(proc.stdout)
        require(result["dependencies"] == 1)
        actual = [update["next"] for group in result["groups"] for job in group["jobs"]
                  for update in job["updates"]]
        require(actual == ([target] if target else []))
        require(result["complete"] == bool(versions) and len(result["warnings"]) == int(not versions))
    return len(CASES)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(dict(revision=REVISION, upstream=capture(args.root.resolve(strict=True)),
                              native=replay(args.binary.resolve(strict=True)))))
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(1, "Same-major versioning comparison failed\n")


if __name__ == "__main__":
    main()
