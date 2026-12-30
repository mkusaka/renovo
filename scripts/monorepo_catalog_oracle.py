#!/usr/bin/env python3
"""Resolve the complete pinned monorepo preset against synthetic, offline metadata."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify

PRESET = "group:monorepos"
PATTERNS = (
    "@angular/material", "org.apache.camel:demo", "org.apache.poi:demo",
    "com.amazonaws:aws-java-sdk-test", "software.amazon.awssdk:test", "org.apache.axis2:test",
    "babel6", "@cds/test", "@embroider/test", "@forge/test", "@fullcalendar/test",
    "com.oracle.database.jdbc:demo", "oxlint", "io.prometheus:simpleclient-test", "russh",
    "@solid-design-system/tokens", "@microsoft/sp-demo", "org.spockframework:spock-core",
    "Syncfusion.Demo", "@testing-library/demo", "@wordpress/demo",
)
PROBE = """
import {json} from 'node:stream/consumers';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
const cases = await json(process.stdin);
for (const {sources,options} of cases) {
const {config}=await resolveConfigPresets(options);
const names={};
for (const [key,url] of Object.entries(sources)) {
  const name=key.slice(4);
  const result=await applyPackageRules({
      ...config,manager:'npm',datasource:'npm',depName:name,packageName:name,
      packageFile:'package.json',currentValue:'1.0.0',newValue:'1.1.0',
      updateType:'minor',sourceUrl:url??undefined
  });
  names[name]=result.groupName;
}
console.log(JSON.stringify({rules:config.packageRules.length,names}));
}
"""


def compare(root, binary):
    verify(root)
    raw = (root / "lib/data/monorepo.json").read_bytes()
    inventory = load(raw)
    for field, size in (("repoGroups", 450), ("orgGroups", 9), ("patternGroups", 21)):
        section = inventory[field]
        require(len(section) == size and sorted(section) == list(section))
    require(set(inventory["repoGroups"]) & set(inventory["patternGroups"]) == {"clarity"})
    urls = [url for entries in inventory["repoGroups"].values()
            for url in ([entries] if isinstance(entries, str) else entries)]
    # Query strings remain outside Renovo's source URL contract.
    supported = [url for url in urls if "?" not in url]
    require(len(urls) == 701 and len(supported) == 699)
    sources = {f"npm:probe-{i}": url for i, url in enumerate(supported)}
    sources.update({f"npm:org-{i}": url + "sample"
                    for i, url in enumerate(inventory["orgGroups"].values())})
    sources.update({"npm:" + name: None for name in PATTERNS})
    # Exercise order across sections, near misses, unknown metadata and local overrides.
    sources.update({"npm:@clr/order": "https://github.com/facebook/react",
                    "npm:eslint-plugin-oxlint": supported[0],
                    "npm:unmatched": None, "npm:miss": supported[0] + "-extra",
                    "npm:custom": supported[0]})
    local = {"matchPackageNames": ["custom"], "groupName": "override"}
    cases = [dict(sources=sources, options=dict(extends=[PRESET], groupName="fallback",
                                               packageRules=[local]))]
    # Give each generated preset and each corresponding package selector a
    # positive witness. Batch below the 128-expansion ceiling (two per group).
    witnesses = {}
    for key, entries in inventory["repoGroups"].items():
        values = [entries] if isinstance(entries, str) else entries
        witnesses[key] = (f"repo-{len(witnesses)}", next(v for v in values if "?" not in v))
    for key, prefix in inventory["orgGroups"].items():
        witnesses[key] = (f"org-{len(witnesses)}", prefix + "example")
    for key, name in zip(inventory["patternGroups"], PATTERNS, strict=True):
        witnesses[key] = (name, None)
    require(len(witnesses) == 479)
    for offset in range(0, len(witnesses), 60):
        keys = list(witnesses)[offset:offset+60]
        subset = {"npm:" + name: url for name, url in (witnesses[key] for key in keys)}
        subset["npm:unmatched"] = None
        generated = ["group:" + key + "Monorepo" for key in keys]
        selectors = [dict(extends=["monorepo:" + key], groupName="selected " + key) for key in keys]
        cases.append(dict(sources=subset, options=dict(extends=generated, groupName="fallback")))
        cases.append(dict(sources=subset, options=dict(packageRules=selectors, groupName="fallback")))
    probe = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(cases).encode(),
        capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    expected, *batches = [load(line) for line in probe.stdout.splitlines()]
    names = expected["names"]
    require(expected["rules"] == 480 and set(names) == {key[4:] for key in sources})
    require(names["custom"] == "override" and names["eslint-plugin-oxlint"] == "oxlint monorepo")
    require(names["@clr/order"] == "react monorepo")
    shadowed = "probe-" + str(supported.index(inventory["repoGroups"]["clarity"]))
    require({name for name, label in names.items() if label == "fallback"}
            == {"unmatched", "miss", shadowed})
    snapshot = {
        "files": {"package.json": json.dumps({"dependencies": dict.fromkeys(names, "1.0.0")})},
        "presets": {PRESET: raw.decode()},
        "sources": sources,
        "releases": dict.fromkeys(sources, ["1.1.0"]),
        "config": json.dumps({"extends": [PRESET], "groupName": "fallback", "packageRules": [local]}),
    }

    def run():
        return subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                              env={}, capture_output=True, timeout=90)

    def check(labels):
        result = run()
        require(result.returncode == 0 and not result.stderr)
        plan = load(result.stdout)
        groups, warnings = normalize(plan, reference=False)
        require(not warnings and plan["dependencies"] == len(labels))
        actual = {}
        for (label, updates), count in groups.items():
            require(count == 1)
            for manager, datasource, name, current, file, target in updates:
                require((manager, datasource, current, file, target)
                        == ("npm", "npm", "1.0.0", "package.json", "1.1.0"))
                require(name not in actual)
                actual[name] = label
        require(actual == labels)
        return len(groups)

    groups = check(names)
    for case, report in zip(cases[1:], batches, strict=True):
        subset = case["sources"]
        labels = report["names"]
        require(set(labels) == {key[4:] for key in subset})
        require(report["rules"] == len(labels) - 1)
        require({name for name, label in labels.items() if label == "fallback"} == {"unmatched"})
        snapshot.update(files={"package.json": json.dumps({"dependencies": dict.fromkeys(labels, "1.0.0")})},
                        config=json.dumps(case["options"]), sources=subset,
                        releases=dict.fromkeys(subset, ["1.1.0"]))
        check(labels)
    snapshot["config"] = json.dumps({"extends": ["group:yarnMonorepo"]})
    snapshot["presets"][PRESET] += " "
    bad = run()
    require(bad.returncode != 0 and not bad.stdout)
    snapshot["config"] = json.dumps({"extends": [PRESET]})
    bad = run()
    require(bad.returncode != 0 and not bad.stdout)
    return dict(revision=REVISION, preset_rules=479, repository_urls=len(supported),
                excluded_queries=len(urls)-len(supported), assignments=len(names),
                individual_presets=len(witnesses), individual_selectors=len(witnesses),
                groups=groups, altered_inventory_rejected=True, different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        sys.exit("Pinned monorepo catalog check failed or unavailable")
