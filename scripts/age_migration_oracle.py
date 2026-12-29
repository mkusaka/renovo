#!/usr/bin/env python3
"""Compare opt-in buffer migration with pinned Renovate at exact UTC cutoffs.

The clock is synthetic. The reference computes each effective threshold and
checks the release timestamp. Renovo runs its actual migration and plan or
digest review commands, without invoking a registry or writing to Git.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify

NOW = 1_700_000_000
CURRENT_RULES = ["> 1 day", ">= 1 day", "<1d", "<= 24 hours"]
CURRENT_AGES = [86399, 86400, 86401, None, -1]
AGE_LABEL = dict(matchCurrentAge=">= 1 day", groupName="selected")
DISABLE = dict(matchDepNames=["local"], enabled=False)
IGNORE = dict(matchManagers=["npm"], ignoreDeps=["local"])
ENABLE = dict(matchPackageNames=["library"], enabled=True)
SKIPPED = [
    [AGE_LABEL, DISABLE], [DISABLE, AGE_LABEL],
    [AGE_LABEL, IGNORE, ENABLE], [ENABLE, AGE_LABEL, DISABLE],
]
KINDS = ("major", "minor", "patch", "digest", "pinDigest")
RELEASES = {"major": "2.0.0", "minor": "1.1.0", "patch": "1.0.1"}
PROFILES = (
    {},
    {"minimumReleaseAge": "1 day"},
    {"minimumReleaseAge": "1 day", "minimumReleaseAgeBuffer": None},
    {"minimumReleaseAge": "1 day", "minimumReleaseAgeBuffer": "0 seconds"},
    {"minimumReleaseAge": "1 day", "minimumReleaseAgeBuffer": "1 hour"},
    {
        "major": {"minimumReleaseAge": "1 day"},
        "minor": {"minimumReleaseAge": "1 day", "minimumReleaseAgeBuffer": None},
        "packageRules": [{"matchManagers": ["npm"], "matchUpdateTypes": ["patch"],
                          "minimumReleaseAge": "7days"}],
    },
    {
        "digest": {"minimumReleaseAge": "3 days"},
        "pinDigest": {"minimumReleaseAge": "1 day", "minimumReleaseAgeBuffer": "5 minutes"},
    },
    {
        "minimumReleaseAge": "1 day",
        "packageRules": [
            {"matchUpdateTypes": ["patch"], "minimumReleaseAgeBuffer": None},
            {"matchUpdateTypes": ["minor"], "minimumReleaseAge": None},
            {"matchUpdateTypes": ["major"], "minimumReleaseAgeBuffer": "1 hour"},
        ],
    },
)
PROBE = r"""
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {getConfig} from './lib/config/defaults.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {calculateMinimumReleaseAgeMs,checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {fetchUpdates} from './lib/workers/repository/process/fetch.ts';
const {now,profiles,kinds,currentRules,currentAges,skippedRules}=JSON.parse(readFileSync(0,'utf8'));
mock.timers.enable({apis:['Date'],now:now*1000});
const results=[];
for (const profile of profiles) {
  const row={};
  for (const kind of kinds) {
    const action=['digest','pinDigest'].includes(kind);
    const dep=action?{manager:'github-actions',datasource:'github-tags',depName:'example/widget'}:
                     {manager:'npm',datasource:'npm',depName:'demo'};
    const cfg=mergeChildConfig({...getConfig(),...dep},profile);
    const resolved=await resolveUpdateTypeConfig(cfg,kind);
    const age=calculateMinimumReleaseAgeMs(resolved)/1000;
    row[kind]=(age?[age-1,age]:[0]).map(elapsed=>{
      const timestamp=new Date((now-elapsed)*1000).toISOString();
      return {elapsed,pending:checkMinimumReleaseAge(resolved,timestamp).isPending};
    });
  }
  results.push(row);
}
const installed=[];
for(const seconds of currentAges) {
  const currentVersionTimestamp=seconds===null?undefined:new Date((now-seconds)*1000).toISOString();
  for(const matchCurrentAge of currentRules) {
    const resolved=await applyPackageRules({
      manager:'npm', datasource:'npm', depName:'demo', currentVersionTimestamp,
      packageRules:[{matchCurrentAge,groupName:'selected'}],
    });
    installed.push(resolved.groupName==='selected');
  }
}
const skipped=[];
for(const packageRules of skippedRules) {
  const item={packageFile:'package.json',deps:[{
    depName:'local',packageName:'library',datasource:'npm',depType:'dependencies',
    currentValue:'^1.0.0', enabled:true
  }]};
  await fetchUpdates({...getConfig(),baseBranch:'main',packageRules},{npm:[item]});
  skipped.push(item.deps[0].skipReason);
}
console.log(JSON.stringify({results,installed,skipped}));
"""


def call(binary, command, payload):
    out = subprocess.run([binary, *command], input=json.dumps(payload).encode(),
                         timeout=15, capture_output=True, check=True, env={})
    require(not out.stderr)
    return load(out.stdout)


def eligible(binary, config, kind, elapsed):
    published = NOW - elapsed
    if kind in RELEASES:
        version = RELEASES[kind]
        plan = call(binary, ["plan"], {
            "files": {"package.json": '{"dependencies":{"demo":"1.0.0"}}'},
            "config": json.dumps(config), "releases": {"npm:demo": [version]},
            "time": {"now": NOW, "published": {"npm:demo": {version: published}}},
        })
        groups, warnings = normalize(plan, reference=False)
        require(plan["dependencies"] == 1 and not warnings and groups.total() <= 1)
        for name, rows in groups:
            require(name == ("npm:demo (major)" if kind == "major" else "npm:demo"))
            require(rows == (("npm", "npm", "demo", "1.0.0", "package.json", version),))
        return bool(groups)

    tag = "v1.2.3"
    current = tag if kind == "pinDigest" else "a" * 40
    ref = tag if current == tag else f"{current} # {tag}"
    workflow = f"jobs:\n  test:\n    steps:\n      - uses: example/widget@{ref}\n"
    result = call(binary, ["review-digest"], {
        "schema": 1, "file": ".github/workflows/test.yml", "workflow": workflow,
        "config": json.dumps(config), "tag": tag, "action": "example/widget",
        "current": current, "next": "b" * 40, "metadata": {"sha": "b" * 40},
        "source_sha256": hashlib.sha256(workflow.encode()).hexdigest(),
        "occurrences": 1, "now": NOW, "published": published,
    })
    require(result["update_type"] == kind and result["status"] in ("checks_passed", "too_recent"))
    return result["status"] == "checks_passed"


def current_decisions(binary, installed):
    decisions = []
    for seconds in CURRENT_AGES:
        published = {"1.1.0": NOW - 2}
        if seconds is not None:
            published["1.0.0"] = NOW - seconds
        for condition in CURRENT_RULES:
            config = dict(groupName="fallback", packageRules=[
                dict(matchCurrentAge=condition, groupName="selected"),
            ])
            plan = call(binary, ["plan"], {
                "files": {"package.json": '{"dependencies":{"demo":"1.0.0"}}'},
                "config": json.dumps(config), "releases": {"npm:demo": ["1.1.0"]},
                "time": {"now": NOW, "published": {"npm:demo": published}},
            })
            require(plan["dependencies"] == 1 and not plan["warnings"])
            group, = plan["groups"]
            require(group["name"] in {"fallback", "selected"})
            decisions.append(group["name"] == "selected")
    require(installed == decisions and sum(decisions) == 8)
    return len(decisions)


def compare(root, binary):
    verify(root)
    reference = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, capture_output=True, check=True, timeout=300,
        input=json.dumps(dict(now=NOW, profiles=PROFILES, kinds=KINDS,
                              currentRules=CURRENT_RULES, currentAges=CURRENT_AGES, skippedRules=SKIPPED)).encode(),
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    data = load(reference.stdout)
    current = current_decisions(binary, data["installed"])
    require(data["skipped"] == ["disabled", "disabled", "ignored", "disabled"])
    for rules in SKIPPED:
        plan = call(binary, ["plan"], {
            "files": {"package.json": '{"dependencies":{"local":"npm:library@^1.0.0"}}'},
            "config": json.dumps(dict(packageRules=rules)), "releases": {"npm:library": ["1.1.0"]},
        })
        require(plan["dependencies"] == 1 and not plan["warnings"] and not plan["groups"])
    rows = data["results"]
    count = 0
    migrate = ["migrate", "--renovate-age-buffer"]
    for config, row in zip(PROFILES, rows, strict=True):
        output = call(binary, migrate, config)
        require(call(binary, migrate, output) == output)
        require(call(binary, ["migrate"], config) == config)
        require(set(row) == set(KINDS))
        for kind, cases in row.items():
            require([case["pending"] for case in cases] in ([True, False], [False]))
            for case in cases:
                require(eligible(binary, output, kind, case["elapsed"]) is not case["pending"])
                count += 1
    require(rows[1]["patch"][-1]["elapsed"] == 88200)
    require(eligible(binary, PROFILES[1], "patch", 86400))
    require(not eligible(binary, call(binary, migrate, PROFILES[1]), "patch", 86400))
    return {"revision": REVISION, "profiles": len(rows), "kinds": len(KINDS),
            "decisions": count, "current_age_decisions": current, "skipped": len(SKIPPED), "different": 0, "unflagged_threshold_preserved": True}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (OSError, KeyError, TypeError, ValueError, IndexError, subprocess.SubprocessError):
        sys.exit("Release-age migration comparison unavailable or mismatched")
