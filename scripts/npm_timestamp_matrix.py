"""Compare both timestamp modes across two exact npm manifests."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from age_migration_oracle import call
from compare import load, normalize, require
from groups_oracle import verify


NOW = 1700000000
FILES = {
    "package.json": '{"dependencies":{"library":"1.0.0","ignored":"1.0.0"}}',
    "tools/package.json": '{"devDependencies":{"helper":"1.0.0"}}',
}
DEPENDENCIES = {"library": "package.json", "helper": "tools/package.json", "ignored": "package.json"}
PROFILES = [
    {"minimumReleaseAge": "1 day", "minimumReleaseAgeBuffer": "30 minutes"},
    {"minimumReleaseAge": "1 day", "minimumReleaseAgeBuffer": "30 minutes",
     "npm": {"minimumReleaseAge": "2 days", "minimumReleaseAgeBuffer": "1 hour"}},
]
MODES = ("timestamp-required", "timestamp-optional")
CUTOFFS = (88200, 176400)
PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {getConfig} from './lib/config/defaults.ts';
import {mergeChildConfig, getManagerConfig} from './lib/config/index.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
const {files,rows,now}=JSON.parse(readFileSync(0,'utf8'));
mock.timers.enable({apis:['Date'],now:now*1000});
const deps=Object.entries(files).flatMap(([path,body])=>
  extractPackageJson(JSON.parse(body),path).deps.map(dep=>({name:dep.depName,path})));
const results=[];
for(const {policy,published} of rows) {
  const cfg=getManagerConfig(mergeChildConfig(getConfig(),policy),'npm');
  const selected=[];
  for(const {name,path} of deps) {
    if(cfg.ignoreDeps.includes(name)) continue;
    const stamp=published[name];
    const date=stamp===undefined?undefined:new Date(stamp*1000).toISOString();
    if(!checkMinimumReleaseAge(cfg,date).isPending) selected.push([name,path]);
  }
  results.push(selected.sort((a,b)=>a[0].localeCompare(b[0])));
}
console.log(JSON.stringify({results}));
"""


def matrix():
    rows = []
    expected = []
    for profile, cutoff in zip(PROFILES, CUTOFFS, strict=True):
        for mode in MODES:
            policy = dict(profile, minimumReleaseAgeBehaviour=mode, ignoreDeps=["ignored"])
            for library, helper in (
                (None, None), (cutoff - 1, cutoff), (cutoff, cutoff - 1),
                (-1, cutoff), (cutoff, None),
            ):
                ages = {"library": library, "helper": helper, "ignored": cutoff}
                rows.append(dict(policy=policy, published={
                    name: NOW - age for name, age in ages.items() if age is not None
                }))
                expected.append([[name, DEPENDENCIES[name]] for name in sorted(("helper", "library"))
                                 if (ages[name] is None and mode == "timestamp-optional")
                                 or (ages[name] is not None and ages[name] >= cutoff)])
    return rows, expected


def run(root, binary):
    verify(root)
    rows, expected = matrix()
    output = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(files=FILES, rows=rows, now=NOW)).encode(),
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        capture_output=True, check=True, timeout=120,
    )
    reference = load(output.stdout)["results"]
    require(reference == expected)
    for row, selected in zip(rows, reference, strict=True):
        plan = call(binary, ["plan"], dict(
            files=FILES, config=json.dumps(row["policy"]),
            releases={"npm:" + name: ["1.0.1"] for name in DEPENDENCIES},
            time=dict(now=NOW, published={
                "npm:" + name: {"1.0.1": stamp} for name, stamp in row["published"].items()
            }),
        ))
        groups, warnings = normalize(plan, reference=False, require_checked_files=True)
        wanted = {(f"npm:{name}", (("npm", "npm", name, "1.0.0", path, "1.0.1"),)): 1
                  for name, path in selected}
        missing = {"npm:" + name + ": missing release timestamp": 1
                   for name in ("helper", "library") if name not in row["published"]
                   and row["policy"]["minimumReleaseAgeBehaviour"] == "timestamp-required"}
        require(plan["dependencies"] == len(DEPENDENCIES) and groups == wanted and warnings == missing)
    return dict(plans=len(rows), manifest_decisions=len(rows) * len(DEPENDENCIES), profiles=len(PROFILES))


class ArgumentParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "invalid npm timestamp comparison arguments\n")


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        report = run(args.root, args.binary.resolve(strict=True))
    except (KeyError, OSError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "npm timestamp comparison failed\n")
    print(json.dumps(report))


if __name__ == "__main__":
    main()
