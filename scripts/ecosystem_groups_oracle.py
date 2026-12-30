#!/usr/bin/env python3
"""Compare five Pulumi groups, Drupal core, and GitHub action digest selectors."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from digest_oracle import cases
from groups_oracle import verify

PROFILE = {"extends": ["group:pulumi", "group:drupal-core", "group:allDigest"]}
ROWS = [
    ("npm", "npm", "package.json", ["@pulumi/aws", "@pulumi/gcp", "pulumi-aws"]),
    ("pip_requirements", "pypi", "requirements.txt", ["pulumi-aws", "pulumi-gcp", "pulumi"]),
    ("gomod", "go", "go.mod", ["github.com/pulumi/aws", "github.com/pulumi/gcp"]),
    ("maven", "maven", "pom.xml", ["com.pulumi:aws", "com.pulumi:gcp"]),
    ("nuget", "nuget", "app.csproj", ["Pulumi.Aws", "Pulumi.Gcp"]),
    ("composer", "packagist", "composer.json", ["drupal/core", "drupal/core-recommended", "drupal/corex"]),
]
PROBE = """
import {readFileSync} from 'node:fs';
import {getConfig} from './lib/config/defaults.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
const {profile,rows,majorCases}=JSON.parse(readFileSync(0,"utf8"));
const {config}=await resolveConfigPresets(profile);
const opts=mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},config);
const files={}, names=[];
for(const [manager,datasource,packageFile,packages] of rows){
 const deps=[];
 for(const name of packages) {
  const dep={datasource,depName:name,packageName:name,currentValue:'1.0.0'};
  const update={newValue:'1.1.0',newVersion:'1.1.0',newMajor:1,newMinor:1,updateType:'minor'};
  const policy=await applyPackageRules({...opts,...dep,...update,manager,packageFile});
  names.push([manager,name,policy.groupName??null,policy.groupSlug??null]);
  deps.push({...dep,updates:[update]});
 }
 files[manager]=[{packageFile,deps}];
}
for(const updateType of ['digest','pinDigest']){
 const policy=await applyPackageRules({...opts,depName:'example/widget',datasource:'github-tags',packageName:'example/widget',manager:'github-actions',updateType});
 names.push(['github-actions',updateType,policy.groupName??null,policy.groupSlug??null]);
}
const report=await branchifyUpgrades(opts,files);
const branches=report.branches.map(b=>[b.branchName,b.upgrades.map(u=>[u.manager,u.depName])]);
const choices=[];
for(const {options,kind} of majorCases){
 const {config}=await resolveConfigPresets(options);
 const policy=mergeChildConfig(getConfig(),config);
 const selected=[];
 for(const [manager,datasource,name] of [
   ['dockerfile','docker','demo'], ['npm','npm','@types/node'], ['npm','npm','@types/node-extra']
 ]){
  const rule=await applyPackageRules({...policy,manager,datasource,depName:name,
    packageName:name,currentValue:'1.0.0',updateType:kind});
  if(rule.enabled!==false) selected.push(name);
 }
 choices.push(selected.sort());
}
console.log(JSON.stringify({names,branches,choices,errors:report.errors.length,warnings:report.warnings.length}));
"""


def major_cases():
    disable = "docker:disableMajor"
    enable = "docker:enableMajor"
    node = "helpers:disableTypesNodeMajor"
    for presets in ([disable], [enable, disable], [disable, enable], [node], [disable, node]):
        for kind in ("major", "minor", "patch"):
            yield dict(options=dict(extends=presets), kind=kind)
    yield dict(options=dict(extends=[disable, node], packageRules=[
        dict(matchDatasources=["docker"], matchUpdateTypes=["major"], enabled=True)]), kind="major")


def compare_major(binary, cases, choices):
    files = {"Dockerfile": "FROM demo:1.0.0\n", "package.json": json.dumps(
        {"dependencies": {"@types/node": "1.0.0", "@types/node-extra": "1.0.0"}})}
    for case, expected in zip(cases, choices, strict=True):
        target = {"major": "2.0.0", "minor": "1.1.0", "patch": "1.0.1"}[case["kind"]]
        releases = {key: [target] for key in ("docker:demo", "npm:@types/node", "npm:@types/node-extra")}
        payload = dict(files=files, config=json.dumps(case["options"]), releases=releases)
        report = run(binary, "plan", payload)
        require(report["dependencies"] == 3 and not report["warnings"])
        actual = sorted((u["dep"]["name"], u["next"]) for g in report["groups"]
                        for job in g["jobs"] for u in job["updates"])
        require(actual == [(name, target) for name in expected])


def snapshot():
    files, releases = {}, {}
    for manager, source, file, names in ROWS:
        releases.update({f"{source}:{name}": ["1.1.0"] for name in names})
        if manager in ("npm", "composer"):
            key = "dependencies" if manager == "npm" else "require"
            body = json.dumps({key: dict.fromkeys(names, "1.0.0")})
        elif manager == "pip_requirements":
            body = "".join(f"{name}==1.0.0\n" for name in names)
        elif manager == "gomod":
            body = "".join(f"require {name} v1.0.0\n" for name in names)
        elif manager == "maven":
            entries = "".join(f"<dependency><groupId>{group}</groupId><artifactId>{artifact}"
                              "</artifactId><version>1.0.0</version></dependency>"
                              for group, artifact in (n.split(":") for n in names))
            body = f"<project><dependencies>{entries}</dependencies></project>"
        else:
            entries = "".join(f'<PackageReference Include="{n}" Version="1.0.0"/>' for n in names)
            body = f"<Project><ItemGroup>{entries}</ItemGroup></Project>"
        files[file] = body
    return dict(files=files, releases=releases, config=json.dumps(PROFILE))


def run(binary, command, payload):
    proc = subprocess.run([binary, command], input=json.dumps(payload).encode(), capture_output=True,
                          env={}, check=True, timeout=30)
    require(not proc.stderr)
    return load(proc.stdout)


def compare(root, binary):
    verify(root)
    policies = list(major_cases())
    probe = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(profile=PROFILE, rows=ROWS, majorCases=policies)).encode(), capture_output=True,
        check=True, timeout=300, env={"PATH": os.environ["PATH"],
                                    "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    result = load(probe.stdout)
    require(result["errors"] == result["warnings"] == 0)
    compare_major(binary, policies, result["choices"])
    selectors = {(manager, name): (title, slug) for manager, name, title, slug in result["names"]}
    require(len(selectors) == 17 and len(result["branches"]) == 9)
    plan = run(binary, "plan", snapshot())
    groups, warnings = normalize(plan, reference=False)
    require(plan["dependencies"] == 15 and not warnings)
    observed = []
    for (label, updates), count in groups.items():
        require(count == 1)
        members = []
        for manager, source, name, current, _, target in updates:
            title, slug = selectors[manager, name]
            expected = title or f"{source}:{name}"
            require(label == (f"{expected} [{slug}]" if slug else expected))
            require(current.removeprefix("v") == "1.0.0" and target.removeprefix("v") == "1.1.0")
            members.append([manager, name])
        observed.append(sorted(members))
    require(sorted(observed) == sorted(sorted(branch) for _, branch in result["branches"]))

    for row in cases()[::4]:
        row["config"] = json.dumps(PROFILE)
        report = run(binary, "review-digest", row)
        kind = "pinDigest" if row["current"] == row["tag"] else "digest"
        title, slug = selectors["github-actions", kind]
        label = title or "github-tags:" + row["action"].rsplit("/", 1)[0]
        require(report["update_type"] == kind and report["status"] == "checks_passed")
        require(report["group"] == (f"{label} [{slug}]" if slug else label))
    return dict(revision=REVISION, groups=len(observed), updates=15, digest_checks=2, policy_cases=len(policies), different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Ecosystem grouping comparison failed or unavailable")
