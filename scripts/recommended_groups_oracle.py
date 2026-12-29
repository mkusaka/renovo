#!/usr/bin/env python3
"""Measure only group assignments for the two pinned Renovate config bundles."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify

HASH = "50422a2058ab15c9d6bd8e671fef3fdc94bf879dde64a7ce71a3c6098d86b225"
PROFILES = ("config:recommended", "config:best-practices")
PROBE = """
import {readFileSync} from 'node:fs';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
const {profiles,updates}=JSON.parse(readFileSync(0,'utf8'));
const results=[];
for (const preset of profiles) {
  const {config}=await resolveConfigPresets({extends:[preset]});
  const full=mergeChildConfig(getConfig(),config);
  const groups=config.packageRules.filter(r=>'groupName' in r).map(({description,...r})=>r);
  const assignments=[];
  for (const [index,u] of updates.entries()) {
    const dep={manager:u.manager,datasource:u.datasource,depName:u.name,packageName:u.name,
      sourceUrl:u.source_url??undefined,updateType:u.update_type,currentValue:'1.0.0'};
    const p=await applyPackageRules({...full,...dep});
    assignments.push({index,group_name:p.groupName??null,group_slug:p.groupSlug??null});
  }
  const omittedRoot=Object.keys(config).filter(k=>!['description','packageRules'].includes(k)).sort();
  const omitted=config.packageRules.filter(r=>!('groupName' in r));
  if(omitted.some(r=>'groupSlug' in r)) throw Error('Missing slug selector');
  results.push({groups,assignments,omittedRoot,omitted:omitted.length});
}
console.log(JSON.stringify({results}));
"""


def samples():
    updates = []

    def add(name, kind="minor", manager="npm", datasource="npm", source=None):
        updates.append(dict(manager=manager, datasource=datasource, name=name,
                            update_type=kind, source_url=source))

    for package in ("commander", "@commander-js/extra-typings",
                    "@simplewebauthn/browser", "@simplewebauthn/server"):
        for kind in ("major", "minor"):
            add(package, kind)
    for kind in ("major", "minor", "patch", "digest", "pinDigest"):
        add("react", kind, source="https://github.com/facebook/react")
        add("actions/upload-artifact", kind, "github-actions", "github-tags")
    add("@types/react")
    add("oxlint")
    add("@glimmer/component")
    add("unknown")
    add("widget", source="https://github.com/vmware/clarity")
    add("@cds/core", source="https://github.com/facebook/react")
    add("ts-jest", "major", source="https://github.com/kulshekhar/ts-jest")
    add("@types/jest", "major")
    add("jest", "major", source="https://github.com/jestjs/jest")
    add("serde", "patch", "cargo", "crate", "https://github.com/serde-rs/serde")
    add("axum", "major", "cargo", "crate", "https://github.com/tokio-rs/axum")
    add("github.com/go-openapi/loads", "patch", "gomod", "go")
    for name in ("symfony/console", "symfony/flex", "illuminate/auth", "api-platform/core"):
        add(name, "minor", "composer", "packagist")
    return updates


def compare(root, binary):
    verify(root)
    catalog = (root / "lib/data/monorepo.json").read_bytes().decode()
    updates = samples()
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        input=json.dumps(dict(profiles=PROFILES, updates=updates)).encode(),
        cwd=root, capture_output=True, timeout=300, check=True,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    observed = load(proc.stdout)["results"]
    reports = []
    for preset, reference in zip(PROFILES, observed, strict=True):
        canonical = json.dumps({"packageRules": reference["groups"]}, ensure_ascii=False,
                               sort_keys=True, separators=(",", ":")).encode()
        require(hashlib.sha256(canonical).hexdigest() == HASH)
        payload = dict(schema=1, preset=preset, catalog=catalog, updates=updates)
        result = subprocess.run([binary, "inspect-recommended-groups"], input=json.dumps(payload).encode(),
                                env={}, capture_output=True, timeout=90, check=True)
        report = load(result.stdout)
        require(not result.stderr and report["scope"] == "group_assignment_only")
        require(report["full_config_supported"] is False)
        require(report["omitted_root_options"] == reference["omittedRoot"])
        require(report["group_rules"] == len(reference["groups"]) == 536)
        require(report["omitted_package_rules"] == reference["omitted"])
        rows = reference["assignments"]
        named = [(r["group_name"], r["group_slug"]) for r in rows if r["group_name"]]
        delta = report["distinct_groups"] - len(set(named))
        if delta:
            sys.exit(f"{preset} distinct group count differs by {delta:+d}")
        require(report["assignments"] == rows and len(rows) == len(updates))
        require(report["ungrouped"] == len(updates)-len(named))
        reports.append(dict(preset=preset, distinct_groups=report["distinct_groups"],
                            group_count_difference=delta, omitted=reference["omitted"]))
    return dict(revision=REVISION, profiles=reports, assignments=len(reports)*len(updates), different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (OSError, KeyError, ValueError, TypeError, subprocess.SubprocessError):
        sys.exit("Recommended group projection check failed or unavailable")
