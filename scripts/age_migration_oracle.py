#!/usr/bin/env python3
"""Compare opt-in buffer migration with pinned Renovate at exact UTC cutoffs.

The clock is synthetic. The reference computes each effective threshold and
checks the release timestamp. Renovo runs its actual migration and plan or
digest review commands, without invoking a registry or writing to Git. The
timestamp probe compares both modes and counts deliberate differences
between the required and optional policies.
"""
import argparse
from datetime import datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify
import schedule_oracle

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
TIMESTAMP_PROFILES = ({}, PROFILES[1], PROFILES[2])
TIMESTAMP_MODES = ("timestamp-required", "timestamp-optional")
SIZES = (
    dict(minimumGroupSize=4, patch={"minimumGroupSize": 1}, minor={"minimumGroupSize": 2}),
    dict(minimumGroupSize=1, patch={"minimumGroupSize": 3}, minor={"minimumGroupSize": 2}),
    dict(minimumGroupSize=1, patch={"minimumGroupSize": 3}, minor={"minimumGroupSize": 2},
         packageRules=[dict(matchUpdateTypes=["patch"], minimumGroupSize=2)]),
)
KIND_WINDOWS = (
    dict(schedule=["* 23 * * *"], patch={"schedule": ["* 22 * * *"]}),
    dict(schedule=["* 22 * * *"], patch={"schedule": ["* 23 * * *"]}),
    dict(schedule=["* 22 * * *"], patch={"schedule": ["* 23 * * *"]},
         packageRules=[dict(matchUpdateTypes=["patch"], schedule=[])]),
)
WILDCARD_NAMES = ("@scope/demo", "blocked", "only-these")
LEGACY_WILDCARDS = (
    {"packagePattern": "*"},
    {"packagePatterns": ["*"]},
    {"packagePatterns": ["*", "^only-"], "excludePackageNames": ["blocked"]},
)
PROBE = r"""
import {readFileSync} from 'node:fs';
import {isScheduledNow} from './lib/workers/repository/update/branch/schedule.ts';
import {mock} from 'node:test';
import {getConfig} from './lib/config/defaults.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {migrateConfig} from './lib/config/migration.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {calculateMinimumReleaseAgeMs,checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {fetchUpdates} from './lib/workers/repository/process/fetch.ts';
const {now,profiles,kinds,currentRules,currentAges,skippedRules,sizes,windows,timestampProfiles,timestampModes,
  legacyWildcards,wildcardNames}=JSON.parse(readFileSync(0,'utf8'));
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
const timestampChecks=timestampProfiles.map(profile=>{
  const cfg=mergeChildConfig(getConfig(),profile);
  if(cfg.minimumReleaseAgeBehaviour!=='timestamp-required') throw Error('changed timestamp default');
  const age=calculateMinimumReleaseAgeMs(cfg)/1000;
  return [null,-1,age?age-1:1,age].map(elapsed=>{
    const timestamp=elapsed===null?undefined:new Date((now-elapsed)*1000).toISOString();
    return {elapsed,age,decisions:timestampModes.map(minimumReleaseAgeBehaviour=>
      checkMinimumReleaseAge({...cfg,minimumReleaseAgeBehaviour},timestamp).isPending)};
  });
});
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
const minima=[];
for(const options of sizes) {
  const row=[];
  for(const kind of ['patch','minor']) {
    const cfg=mergeChildConfig({...getConfig(),manager:'npm',datasource:'npm',depName:'picocolors'},options);
    row.push((await resolveUpdateTypeConfig(cfg,kind)).minimumGroupSize);
  }
  minima.push(row);
}
const permissions=[];
for(const options of windows) {
  const row=[];
  for(const kind of ['patch','minor']) {
    const cfg=mergeChildConfig({...getConfig(),timezone:'UTC',manager:'npm',datasource:'npm',depName:'picocolors'},options);
    row.push(isScheduledNow(await resolveUpdateTypeConfig(cfg,kind)));
  }
  permissions.push(row);
}
const wildcards=[];
for (const legacy of legacyWildcards) {
  const {migratedConfig}=migrateConfig({packageRules:[{...legacy,groupName:'all'}]});
  const groups=[];
  for (const packageName of wildcardNames) {
    const rule=await applyPackageRules({packageName,depName:packageName,manager:'npm',
      datasource:'npm',packageRules:migratedConfig.packageRules});
    groups.push(rule.groupName??null);
  }
  wildcards.push({migratedConfig,groups});
}
console.log(JSON.stringify({results,timestampChecks,installed,skipped,minima,permissions,wildcards}));
"""


def call(binary, command, payload):
    out = subprocess.run([binary, *command], input=json.dumps(payload).encode(),
                         timeout=15, capture_output=True, check=True, env={})
    require(not out.stderr)
    return load(out.stdout)


def eligible(binary, config, kind, elapsed, *, missing_pending=False, projected=False):
    published = None if elapsed is None else NOW - elapsed
    if kind in RELEASES:
        version = RELEASES[kind]
        plan = call(binary, ["plan-renovate-defaults" if projected else "plan"], {
            "files": {"package.json": '{"dependencies":{"demo":"1.0.0"}}'},
            "config": json.dumps(config), "releases": {"npm:demo": [version]},
            "time": {"now": NOW, "published": {} if published is None else {"npm:demo": {version: published}}},
        })
        if projected:
            require(plan["scope"] == "npm_auto_and_release_age_buffer")
        groups, warnings = normalize(plan, reference=False)
        expected_warnings = {"npm:demo: missing release timestamp": 1} if missing_pending else {}
        require(plan["dependencies"] == 1 and warnings == expected_warnings and groups.total() <= 1)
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


def timestamp_decisions(binary, rows):
    required_matches = optional_matches = optional_gaps = 0
    for profile, age, cases in zip(TIMESTAMP_PROFILES, (0, 88200, 86400), rows, strict=True):
        config = call(binary, ["migrate", "--renovate-age-buffer"], profile)
        required = dict(config, minimumReleaseAgeBehaviour=TIMESTAMP_MODES[0])
        optional = dict(config, minimumReleaseAgeBehaviour=TIMESTAMP_MODES[1])
        migration = subprocess.run(
            [binary, "migrate", "--renovate-age-buffer"], input=json.dumps(optional).encode(),
            env={}, capture_output=True, timeout=15)
        require(migration.returncode == 1 and not migration.stdout
                and migration.stderr == b"renovo: migration failed\n")
        for case, elapsed in zip(cases, (None, -1, age - 1 if age else 1, age), strict=True):
            require(case["elapsed"] == elapsed and case["age"] == age)
            upstream_required, upstream_optional = case["decisions"]
            expected_gap = elapsed is None and age > 0
            actual = not eligible(binary, required, "patch", elapsed, missing_pending=expected_gap)
            require(actual is upstream_required)
            require((actual is not upstream_optional) is expected_gap)
            require((not eligible(binary, optional, "patch", elapsed)) is upstream_optional)
            optional_matches += 1
            required_matches += 1
            optional_gaps += expected_gap
    return dict(required_matches=required_matches, optional_matches=optional_matches,
                optional_policy_differences=optional_gaps)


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


def workspace_windows(report, patch):
    """Intersect independently captured UTC windows and the patch-age boundary."""
    schedule_oracle.validate(report)
    require(patch == [{"elapsed": 88199, "pending": True}, {"elapsed": 88200, "pending": False}])
    instants = [int(datetime.fromisoformat(instant.replace("Z", "+00:00")).timestamp())
                for instant in report["instants"][1:5]]
    published = instants[1] - patch[1]["elapsed"]
    windows = [(now, bit == "1" and now - published >= patch[1]["elapsed"])
               for now, bit in zip(instants, report["results"]["monthly"][1:5], strict=True)]
    require([ready for _, ready in windows] == [False, True, True, False])
    return published, windows


def workspace_decisions(binary, patch):
    published, windows = workspace_windows(load(schedule_oracle.REFERENCE.read_bytes()), patch)
    fixture = Path(__file__).resolve().parents[1] / "fixtures/npm-workspace"
    paths = ["api/package.json", "web/package.json"]
    files = ["package.json", "package-lock.json", *paths]
    before = {path: (fixture / "before" / path).read_text() for path in files}
    after = {path: (fixture / "after" / path).read_text() for path in files}
    owner = dict(manager="npm", root=".", manifest="package.json", lockfile="package-lock.json", members=paths)
    shared = dict(affected_groups={"weekly": paths}, conflicts=[], blockers=["shared_resolution_disabled"])
    config = call(binary, ["migrate", "--renovate-age-buffer"], dict(
        PROFILES[1], groupName="weekly", minimumGroupSize=2, schedule=["monthly"], timezone="UTC"))
    require(config["minimumReleaseAgeBuffer"] == "30 minutes")
    expected = []
    for path in paths:
        dep = dict(manager="npm", datasource="npm", file=path, name="picocolors", current="1.1.0")
        expected.append(dict(manager="npm", workspace=path.split("/")[0], updates=[dict(dep=dep, next="1.1.1")]))

    def check(now, ready, *, rules=config, source=before, missing=False):
        releases = {"npm:picocolors": ["1.1.1"]}
        dates = {} if missing else {"npm:picocolors": {"1.1.1": published}}
        request = dict(files=source, releases=releases, config=json.dumps(rules),
                       time=dict(now=now, published=dates))
        plan = call(binary, ["plan"], request)
        require(plan["dependencies"] == 2)
        require(plan["warnings"] == (["npm:picocolors: missing release timestamp"] if missing else []))
        require(plan["workspaces"] == [dict(owner, shared_lock=shared) if ready else owner])
        require(plan["groups"] == ([dict(name="weekly", checked_files=paths, jobs=expected)] if ready else []))
        if ready:
            require(call(binary, ["patch", "weekly"], request) == {path: after[path] for path in paths})

    for now, ready in windows:
        check(now, ready)
    cutoff = windows[1][0]
    check(cutoff, False, missing=True)
    check(cutoff, False, rules=dict(config, minimumGroupSize=3))
    check(cutoff, False, rules=dict(config, packageRules=[
        dict(matchFileNames=[paths[0]], minimumReleaseAge="2 days")]))
    check(cutoff, False, source=after)
    return len(windows) + 4


def check_workspace_group(binary, config, web, ready):
    files = {"package.json": json.dumps(dict(private=True, workspaces=["api", "web"]))}
    for member, version in [("api", "1.1.0"), ("web", web)]:
        files[f"{member}/package.json"] = json.dumps(dict(name=member, dependencies=dict(picocolors=version)))
    request = dict(files=files, releases={"npm:picocolors": ["1.1.1"]},
                   config=json.dumps(dict(config, groupName="weekly", timezone="UTC")), time={"now": NOW})
    plan = call(binary, ["plan"], request)
    require(plan["dependencies"] == 2 and not plan["warnings"])
    if not ready:
        require(not plan["groups"])
        return
    group, = plan["groups"]
    require(group["name"] == "weekly" and group["checked_files"] == ["api/package.json", "web/package.json"])
    require([(job["workspace"], update["dep"]["current"], update["next"])
             for job in group["jobs"] for update in job["updates"]] ==
            [("api", "1.1.0", "1.1.1"), ("web", web, "1.1.1")])


def size_decisions(binary, minima):
    # Renovate's getMinimumGroupSize takes the highest effective upgrade minimum.
    require(minima == [[1, 2], [3, 2], [2, 2]])
    for options, limits in zip(SIZES, minima, strict=True):
        check_workspace_group(binary, options, "1.0.0", max(limits) <= 2)
    return len(minima)


def kind_decisions(binary, permissions):
    # Homogeneous groups use a single upstream schedule. For mixed windows we
    # check Renovo's per-update filter and a two-member minimum independently.
    require(permissions == [[True, False], [False, True], [True, True]])
    for options, (patch, minor) in zip(KIND_WINDOWS, permissions, strict=True):
        config = dict(options, minimumGroupSize=2)
        check_workspace_group(binary, config, "1.1.0", patch)
        check_workspace_group(binary, config, "1.0.0", patch and minor)
    return len(permissions) * 2


def wildcard_decisions(binary, rows):
    manifest = json.dumps({"dependencies": dict.fromkeys(WILDCARD_NAMES, "1.0.0")})
    releases = {"npm:" + name: ["1.1.0"] for name in WILDCARD_NAMES}
    for legacy, row in zip(LEGACY_WILDCARDS, rows, strict=True):
        mixed = "excludePackageNames" in legacy
        selectors = ["*", "/^only-/", "!blocked"] if mixed else ["*"]
        expected = {"packageRules": [{"groupName": "all", "matchPackageNames": selectors}]}
        require(row["migratedConfig"] == expected)
        groups = ["all", None, "all"] if mixed else ["all"] * len(WILDCARD_NAMES)
        require(row["groups"] == groups)
        output = call(binary, ["migrate"], {"packageRules": [dict(legacy, groupName="all")]})
        require(output == expected and call(binary, ["migrate"], output) == output)
        plan = call(binary, ["plan"], dict(files={"package.json": manifest},
                    releases=releases, config=json.dumps(output)))
        actual, warnings = normalize(plan, reference=False, require_checked_files=True)
        grouped = {}
        for name, label in zip(WILDCARD_NAMES, groups, strict=True):
            grouped.setdefault(label or "npm:" + name, []).append(
                ("npm", "npm", name, "1.0.0", "package.json", "1.1.0"))
        require(plan["dependencies"] == len(WILDCARD_NAMES) and not warnings)
        require(actual == {(label, tuple(updates)): 1 for label, updates in grouped.items()})
    return len(rows) * len(WILDCARD_NAMES)


def compare(root, binary):
    verify(root)
    reference = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, capture_output=True, check=True, timeout=300,
        input=json.dumps(dict(now=NOW, profiles=PROFILES, kinds=KINDS,
                              currentRules=CURRENT_RULES, currentAges=CURRENT_AGES,
                              skippedRules=SKIPPED, sizes=SIZES, windows=KIND_WINDOWS,
                              timestampProfiles=TIMESTAMP_PROFILES, timestampModes=TIMESTAMP_MODES,
                              legacyWildcards=LEGACY_WILDCARDS, wildcardNames=WILDCARD_NAMES)).encode(),
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    data = load(reference.stdout)
    windows = kind_decisions(binary, data["permissions"])
    sizes = size_decisions(binary, data["minima"])
    current = current_decisions(binary, data["installed"])
    timestamp_modes = timestamp_decisions(binary, data["timestampChecks"])
    wildcard_matches = wildcard_decisions(binary, data["wildcards"])
    require(data["skipped"] == ["disabled", "disabled", "ignored", "disabled"])
    for rules in SKIPPED:
        plan = call(binary, ["plan"], {
            "files": {"package.json": '{"dependencies":{"local":"npm:library@^1.0.0"}}'},
            "config": json.dumps(dict(packageRules=rules)), "releases": {"npm:library": ["1.1.0"]},
        })
        require(plan["dependencies"] == 1 and not plan["warnings"] and not plan["groups"])
    rows = data["results"]
    count = projected_count = 0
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
                if kind in RELEASES:
                    require(eligible(binary, config, kind, case["elapsed"], projected=True) is not case["pending"])
                    projected_count += 1
    workspace = workspace_decisions(binary, rows[1]["patch"])
    require(eligible(binary, PROFILES[1], "patch", 86400))
    require(not eligible(binary, call(binary, migrate, PROFILES[1]), "patch", 86400))
    return {"revision": REVISION, "profiles": len(rows), "kinds": len(KINDS),
            "kind_windows": windows, "size_decisions": sizes, "workspace_decisions": workspace,
            "decisions": count, "projected_default_decisions": projected_count, "current_age_decisions": current, "skipped": len(SKIPPED),
            "different": 0, "timestamp_modes": timestamp_modes,
            "legacy_wildcard_decisions": wildcard_matches,
            "unflagged_threshold_preserved": True}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (OSError, KeyError, TypeError, ValueError, IndexError, subprocess.SubprocessError):
        sys.exit("Release-age migration comparison unavailable or mismatched")
