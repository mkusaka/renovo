"""Compare group:recommended overrides with the explicit Renovo projection."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from presets_oracle import PROBE, SNAPSHOT, SNAPSHOT_HASH, verify

CAPTURE = Path(__file__).resolve().parents[1] / "tests/fixtures/preset_collisions.json"
MEMBERS = ("@glimmer/component", "symfony/console")
REPLACEMENTS = {
    "{{replace 'a' 'c' depName}}": "replace-'a'-'c'-depname",
    '{{replace "api-" "" packageName}}': 'replace-"api-"-""-packagename',
    "{{replace '/' '-' depName}}": "replace-''-'-'-depname",
    "{{replace '@' '_' depName}}": "replace-'@'-'_'-depname",
    "Tools {{replace '-' ' ' depName}}": "tools-replace-'-'-'-'-depname",
    "{{replace '_' 'v.' depName}}": "replace-'_'-'v.'-depname",
}


def variants(cases):
    for title in ({}, {"groupName": "Unsorted"}, {"groupName": "Unsorted", "groupSlug": "fallback"},
                  {"groupName": "Tools", "separateMajorMinor": False}):
        yield title
    yield {"groupName": "Tools", "packageRules": [{
        "matchPackageNames": ["symfony/console", "@glimmer/component"], "groupName": "Local"}]}
    for title in (None, "Repo {{manager}}"):
        yield {"packageRules": [{"matchPackageNames": ["ts-jest"], "groupName": title}]}
    for slug, separate in (("js", False), ("{{datasource}}", True)):
        yield {"packageRules": [{"matchManagers": ["npm"], "groupName": "Unified",
                                 "groupSlug": slug, "separateMajorMinor": separate}]}
    yield cases["explicit"]["options"]
    yield cases["template"]["options"]
    yield {"packageRules": [{"matchPackageNames": ["@glimmer/component"],
                              "groupName": "Framework", "groupSlug": None}]}
    for title in REPLACEMENTS:
        yield {"packageRules": [{"matchPackageNames": list(MEMBERS), "groupName": title}]}


def partition(rows):
    result = []
    for row in rows:
        items = []
        for update in row:
            dep = update["dep"]
            items.append((dep["manager"], dep["datasource"], dep["file"], dep["name"],
                          dep["current"], update["next"]))
        require(items)
        result.append(sorted(items))
    require(sum(map(len, result)) == 9)
    return sorted(result)


def compare(root, binary):
    verify(root)
    snapshot = SNAPSHOT.read_bytes()
    capture = load(CAPTURE.read_bytes())
    require(hashlib.sha256(snapshot).hexdigest() == SNAPSHOT_HASH == capture["snapshot_sha256"])
    require(capture["revision"] == REVISION)
    cases = capture["cases"]
    options = list(variants(cases))
    # Keep exactly the extraction and branchification path used by the base probe.
    source = PROBE.replace("const resolved = (await resolveConfigPresets({extends:['group:recommended']})).config;",
                           "for (const opts of " + json.dumps(options) + ") {" +
                           "const resolved = (await resolveConfigPresets({extends:['group:recommended'], ...opts})).config;")
    source = source.replace("branch:b.branchName,", "branch:b.branchName,display:b.groupName??null,")
    source = source.replace("console.log(JSON.stringify({rules:resolved.packageRules,selectors,branches}));",
                            "console.log(JSON.stringify({selectors,branches})); }")
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", source],
        cwd=root, input=snapshot, capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"})
    for config, line in zip(options, proc.stdout.splitlines(), strict=True):
        report = load(line)
        branches = report["branches"]
        title = config.get("packageRules", [{}])[0].get("groupName")
        identity = REPLACEMENTS.get(title)
        if identity:
            require(sorted(r["key"] for r in report["selectors"]
                           if r["title"] == title and r["slug"] == identity)
                    == ["npm:@glimmer/component", "packagist:symfony/console"])
            require(tuple(sorted(u["dep"]["name"] for b in branches
                                 if b["branch"] == "renovate/" + identity
                                 for u in b["updates"])) == MEMBERS)
        for case in cases.values():
            if config == case["options"]:
                selectors = {r["key"]: [r["title"], r["slug"]] for r in report["selectors"]}
                members = {b["branch"]: sorted(u["dep"]["name"] for u in b["updates"])
                           for b in branches}
                require(selectors == case["selectors"] and members == case["branches"])
        request = load(snapshot)
        request["config"] = json.dumps({"extends": ["renovo:recommendedGroups"],
                                        "groupSingleUpdates": False, **config})
        result = subprocess.run([binary, "plan"], env={}, check=True, timeout=30,
                                input=json.dumps(request).encode(), capture_output=True)
        planned = load(result.stdout)
        require(not result.stderr and not planned["warnings"] and planned["dependencies"] == 9)
        local = []
        expected_labels = {tuple(sorted(u["dep"]["name"] for u in b["updates"])): b["display"]
                           for b in branches}
        require(len(expected_labels) == len(branches))
        for group in planned["groups"]:
            updates = []
            for job in group["jobs"]:
                require(all(u["dep"]["manager"] == job["manager"] for u in job["updates"]))
                updates.extend(job["updates"])
            key = tuple(sorted(u["dep"]["name"] for u in updates))
            if identity and key == MEMBERS:
                require(group["name"] == identity and len(group["jobs"]) == 2)
            require(group["display_group_name"] == expected_labels.pop(key))
            local.append(updates)
        require(not expected_labels)
        require(partition(local) == partition(b["updates"] for b in branches))
    return dict(variants=len(options), updates=9 * len(options), different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary.resolve(strict=True))))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(1, "Preset override comparison failed\n")
