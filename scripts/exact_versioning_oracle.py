#!/usr/bin/env python3
"""Compare explicit exact versioning with the real pinned lookup pipeline."""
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
    ("1.2.3", ["1.2.3", "1.2.4", "2.0.0"]),
    ("1.2.3", ["1.2.4"]),
    ("1.2.3", []),
    ("^1.2.3", ["1.2.3", "1.3.0"]),
    ("~1.2.3", ["1.2.3", "1.2.4"]),
    ("v1.2.3", ["v1.2.4", "1.2.3"]),
    ("1.2.3-beta.1", ["1.2.3", "1.2.3-beta.2"]),
    ("1.2.3+build", ["1.2.3", "1.2.3+other"]),
)
# Plain stable strings are valid for the versioning comparator, but are not
# extracted by the native npm literal manifest manager.
OPAQUE = ("stable", ["stable", "newer"])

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
      versioning:'exact',ignoreUnstable:false,pinDigests:false};
  const {val,err}=(await lookupUpdates(config)).unwrap();
  if(err||!val||lookups!==1||val.updates.length!==0||val.skipReason)
    throw Error('unexpected exact lookup result');
  result.push([val.currentVersion??null,val.warnings.length]);
}
console.log(JSON.stringify({rows:result}));
"""


def capture(root):
    verify(root)
    with TemporaryDirectory() as home:
        proc = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            env={"PATH": os.environ["PATH"], "HOME": home,
                 "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"},
            input=json.dumps([*CASES, OPAQUE]).encode(), capture_output=True,
            check=True, timeout=120,
        )
    expected = [[current if versions else None, int(not versions)]
                for current, versions in [*CASES, OPAQUE]]
    actual = load(proc.stdout)
    require(set(actual) == {"rows"})
    require(json.dumps(actual["rows"]) == json.dumps(expected))
    return len(expected)


def replay(binary):
    for current, releases in CASES:
        snapshot = dict(
            config="{versioning:'exact'}",
            files={"package.json": json.dumps({"dependencies": {"fixture": current}})},
            releases={"npm:fixture": releases},
        )
        proc = subprocess.run([binary, "plan-evidence"], env={},
                              input=json.dumps(snapshot).encode(), capture_output=True,
                              check=True, timeout=30)
        require(not proc.stderr)
        result = load(proc.stdout)
        require(result["dependencies"] == 1 and result["groups"] == [])
        require(type(result["complete"]) is bool and result["complete"] == bool(releases))
        require(result["unusable_catalog"] == (not releases))
        require(len(result["warnings"]) == int(not releases))
    return len(CASES)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        upstream = capture(args.root.resolve(strict=True))
        native = replay(args.binary.resolve(strict=True))
        print(json.dumps(dict(revision=REVISION, upstream=upstream, native=native,
                              updates=0, incomplete_catalog_controls=1)))
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError,
            subprocess.SubprocessError):
        parser.exit(1, "Exact versioning comparison failed\n")


if __name__ == "__main__":
    main()
