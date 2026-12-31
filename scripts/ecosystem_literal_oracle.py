#!/usr/bin/env python3
"""Compare the three explicit stable literal profiles against pinned lookup."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tarfile
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from groups_oracle import verify

KINDS = (
    ("helmv3", "helm", "helm", "fixture"),
    ("terraform", "terraform-provider", "hashicorp", "example/demo"),
    ("nuget", "nuget", "nuget", "Fixture"),
)
CASES = (
    ("1.2.3", ["1.2.3", "1.2.4", "1.3.0", "2.0.0"], ["1.3.0", "2.0.0"]),
    ("1.2.3", ["1.2.4", "1.3.0"], ["1.3.0"]),
    ("1.2.3", ["2.0.0"], ["2.0.0"]),
    ("0.2.3", ["0.3.0", "1.0.0"], ["0.3.0", "1.0.0"]),
    ("1.2.3", [], []),
    ("1.2.3", ["1.0.0", "1.2.2"], []),
    ("1.2.3", ["1.2.3"], []),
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
const rows=[];
for (const [manager,datasource,versioning,name,current,releases] of JSON.parse(readFileSync(0,'utf8'))) {
  reset();
  let lookups=0;
  getDatasourceFor(datasource).getReleases=async()=> {
    lookups++;
    return {releases:releases.map(version=>({version}))};
  };
  const config={...getConfig(),manager,datasource,versioning,
      packageName:name,depName:name,currentValue:current,pinDigests:false};
  const {val,err}=(await lookupUpdates(config)).unwrap();
  if(err||!val||lookups!==1||val.skipReason) throw Error('unexpected literal lookup result');
  rows.push([val.updates.map(u=>u.newValue).sort(),val.warnings.length]);
}
console.log(JSON.stringify({rows}));
"""


def rows():
    for manager, datasource, versioning, name in KINDS:
        for current, releases, expected in CASES:
            yield manager, datasource, versioning, name, current, releases, [] if versioning == "nuget" else expected


def capture(root):
    verify(root)
    with TemporaryDirectory() as home:
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH":os.environ["PATH"], "HOME":home, "LOG_LEVEL":"fatal", "RENOVATE_X_IGNORE_RE2":"true"},
            input=json.dumps([list(row[:-1]) for row in rows()]).encode(), capture_output=True, check=True, timeout=120)
    expected = [[sorted(row[-1]), int(not row[-2])] for row in rows()]
    require(load(result.stdout) == {"rows": expected})
    return len(expected)


def manifest(versioning, current):
    if versioning == "helm":
        return {"Chart.yaml": f'apiVersion: v2\nname: demo\nversion: 0.1.0\ndependencies:\n  - name: fixture\n    version: "{current}"\n    repository: https://charts.example.invalid\n'}
    if versioning == "hashicorp":
        return {"main.tf": 'terraform {\n  required_providers {\n    fixture = {\n      source = "example/demo"\n      version = "'+current+'"\n    }\n  }\n}\n'}
    return {"App.csproj": '<Project Sdk="Microsoft.NET.Sdk"><ItemGroup><PackageReference Include="Fixture" Version="'+current+'" /></ItemGroup></Project>'}


def replay(binary):
    count = 0
    for manager, datasource, versioning, name, current, releases, expected in rows():
        for command, config in (("plan-evidence", {"versioning":versioning}), ("plan-renovate-defaults", {})):
            snapshot = dict(config=json.dumps(config), files=manifest(versioning,current),
                            releases={datasource+":"+name:releases})
            proc = subprocess.run([binary,command], env={}, input=json.dumps(snapshot).encode(),
                                  capture_output=True, check=True, timeout=30)
            require(not proc.stderr)
            report = load(proc.stdout)
            if command == "plan-renovate-defaults":
                require(report["additional_supported_default_versionings"] == ["helm", "hashicorp", "nuget", "cargo", "ruby", "pep440", "maven", "gradle", "github-actions"])
            require(report["dependencies"] == 1 and report["complete"] == bool(releases))
            updates = [u for g in report["groups"] for job in g["jobs"] for u in job["updates"]]
            require(all(u["dep"]["manager"] == manager and u["dep"]["name"] == name for u in updates))
            require(sorted(u["next"] for u in updates) == sorted(expected))
            require(len(report["warnings"]) == int(not releases))
            count += 1
    return count


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args=parser.parse_args()
    try:
        print(json.dumps(dict(revision=REVISION, upstream=capture(args.root.resolve(strict=True)),
                              native=replay(args.binary.resolve(strict=True)))))
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(1, "Literal ecosystem versioning comparison failed\n")


if __name__ == "__main__":
    main()
