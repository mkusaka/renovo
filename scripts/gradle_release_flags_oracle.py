"""Fixed Gradle datasource channel/deprecation comparison and deliberate holds."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify

PROBE = """
import {readFileSync} from 'node:fs';
import {GradleVersionDatasource} from './lib/modules/datasource/gradle-version/index.ts';
import gradleVersion from './lib/modules/versioning/gradle/index.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
const input=JSON.parse(readFileSync(0,'utf8'));
const rows=[];
for(const scenario of input){
  const datasource=new GradleVersionDatasource();
  const registry='https://example.invalid/';
  datasource.http={getJson:async (url,opts,schema)=>{
    if(url!==registry) throw Error('Unexpected intercepted Gradle request');
    return {body:schema.parse(scenario.releases)};
  }};
  const releases=(await datasource._getReleases({registryUrl:registry}))?.releases??[];
  const candidates=filterVersions({ignoreUnstable:true,ignoreDeprecated:scenario.ignoreDeprecated},
      scenario.current,scenario.current,releases,gradleVersion);
  rows.push({
    releases:releases.map(row=>({version:row.version,deprecated:!!row.isDeprecated})),
    candidates:candidates.map(row=>row.version)
  });
}
console.log(JSON.stringify({rows}));
"""


def cases():
    normal = [{"version": "8.5.0"}, {"version": "8.5.1", "broken": True}, {"version": "8.5.2"}]
    yield dict(label="channels", current="8.5.0", ignoreDeprecated=True, hold=False,
               releases=[{"version": "8.5.0"}, {"version": "8.5.1", "snapshot": True},
                         {"version": "8.5.2", "nightly": True},
                         {"version": "8.5.3", "snapshot": True, "nightly": True, "broken": True},
                         {"version": "8.5.4", "snapshot": False, "nightly": False, "broken": False},
                         {"version": "8.5.4"}],
               expected=[("8.5.0", False), ("8.5.4", False), ("8.5.4", False)],
               candidates=["8.5.4", "8.5.4"])
    yield dict(label="all-excluded", current="8.5.0", ignoreDeprecated=True, hold=False,
               releases=[{"version": "8.5.1", "snapshot": True}, {"version": "8.5.2", "nightly": True}],
               expected=[], candidates=[])
    for current, ignore, releases, candidates in [
        ("8.5.0", True, normal, ["8.5.2"]),
        ("8.5.0", False, normal, ["8.5.1", "8.5.2"]),
        ("8.4.0", True, normal, ["8.5.0", "8.5.1", "8.5.2"]),
        ("8.5.0", True, [dict(normal[0], broken=True), *normal[1:]], ["8.5.1", "8.5.2"]),
    ]:
        yield dict(label="broken-context", current=current, ignoreDeprecated=ignore, hold=True,
                   releases=releases, expected=[(r["version"], r.get("broken", False)) for r in releases],
                   candidates=candidates)
    for field, value in [("snapshot", "false"), ("nightly", None), ("broken", 0)]:
        yield dict(label="malformed", current="8.5.0", ignoreDeprecated=True, hold=True,
                   releases=[{"version": "8.5.0"}, {"version": "8.5.1", field: value}],
                   expected=[("8.5.0", False)], candidates=[])
    yield dict(label="conflicting-duplicate", current="8.5.0", ignoreDeprecated=True, hold=True,
               releases=[{"version": "8.5.0"}, {"version": "8.5.1"}, {"version": "8.5.1", "snapshot": True}],
               expected=[("8.5.0", False), ("8.5.1", False)], candidates=["8.5.1"])
    yield dict(label="unknown-yanked", current="8.5.0", ignoreDeprecated=True, hold=True,
               releases=[{"version": "8.5.0"}, {"version": "8.5.1", "yanked": True}],
               expected=[("8.5.0", False), ("8.5.1", False)], candidates=["8.5.1"])


def capture(root, scenarios):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(scenarios).encode(), capture_output=True, check=True, timeout=120,
        env={"PATH": os.environ["PATH"], "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"})
    result = load(proc.stdout)
    require(set(result) == {"rows"} and len(result["rows"]) == len(scenarios))
    return result["rows"]


def check_source(scenarios, reference):
    for case, row in zip(scenarios, reference, strict=True):
        require(row["releases"] == [dict(version=version, deprecated=deprecated)
                                    for version, deprecated in case["expected"]])
        require(row["candidates"] == case["candidates"])


def replay(binary, scenarios, reference):
    holds = positive = inventory = 0
    for case, row in zip(scenarios, reference, strict=True):
        data = json.dumps(case["releases"]).encode()
        raw = subprocess.run([binary, "releases-for", "gradle-version", "gradle"],
                             input=data, capture_output=True, env={}, timeout=15, check=True)
        require(not raw.stderr)
        # Existing raw inventory compatibility, including the legacy
        # generic decoder's yanked flag, remains unchanged.
        names = sorted(set(r["version"] for r in case["releases"] if not r.get("yanked")))
        require(json.loads(raw.stdout) == names)
        inventory += 1
        planned = subprocess.run([binary, "releases-for-plan", "gradle-version", "gradle"],
                                 input=data, capture_output=True, env={}, timeout=15)
        if case["hold"]:
            require(planned.returncode != 0 and not planned.stdout)
            holds += 1
        else:
            require(planned.returncode == 0 and not planned.stderr)
            names = sorted(set(item["version"] for item in row["releases"]))
            require(json.loads(planned.stdout) == names)
            positive += 1
    return dict(revision=REVISION, source_scenarios=len(scenarios),
                accepted_comparisons=positive, deliberate_name_projection_holds=holds,
                inventory_comparisons=inventory, different=0, external_requests=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        scenarios = list(cases())
        reference = capture(args.root, scenarios)
        check_source(scenarios, reference)
        print(json.dumps(replay(args.binary.resolve(strict=True), scenarios, reference)))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        sys.exit("Gradle release flag comparison failed")


if __name__ == "__main__":
    main()
