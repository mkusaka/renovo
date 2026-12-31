"""Replay eleven fixture policies and five fixed override regressions."""
import argparse
import hashlib
import json
from pathlib import Path
import sys

from best_practices_oracle import ROOT, capture, compare_inspections, equal
from compare import REVISION, load, require

# A global group applies to all probes. The remaining selectors cover the
# two npm dependency types, but neither Actions nor the regex manager.
FIXTURES = {
    "cargo-ranges/self.snapshot.json": "global",
    "dep-types/npm.snapshot.json": "npm",
    "edits/mixed.snapshot.json": "global",
    "mixed.json": "npm",
    "oracle/groups.snapshot.json": "npm",
    "oracle/identity.snapshot.json": "global",
    "oracle/slug-manager.snapshot.json": "global",
    "oracle/slug.snapshot.json": "global",
    "oracle/templates.snapshot.json": "npm",
    "provider-matrix.json": "global",
    "public-plan.json": "npm",
}
POLICIES_SHA256 = "fadcd214c69401ac4863ee254e2bf1293797948a5a7661a8ae2eb32ea0330fa6"


# The empty group, an explicit null, whitespace and an unexpanded template
# have different meanings before branch naming. Probe each on the same matrix.
REGRESSIONS = {
    "manager_age": {
        "extends": ["config:best-practices"],
        "minimumReleaseAge": "7 days", "minimumReleaseAgeBuffer": "2 hours",
        "npm": {"minimumReleaseAge": "9 days", "minimumReleaseAgeBuffer": "1 hour"},
        "github-actions": {"minimumReleaseAge": "4 days", "minimumReleaseAgeBuffer": None},
        "packageRules": [{"matchManagers": ["npm"], "matchUpdateTypes": ["patch"],
                          "minimumReleaseAge": "1 day"}],
    },
    "group_reset": {
        "extends": ["config:best-practices", "group:allNonMajor"],
        "groupName": "",
        "packageRules": [
            {"matchManagers": ["npm"], "groupName": ""},
            {"matchDepTypes": ["devDependencies"], "matchUpdateTypes": ["patch"], "groupName": " "},
            {"matchManagers": ["github-actions"], "matchUpdateTypes": ["digest"], "groupName": "{{manager}}"},
        ],
    },
    "age_reset": {
        "extends": ["config:best-practices"],
        "minimumReleaseAge": "7 days",
        "minimumReleaseAgeBuffer": "1 hour",
        "packageRules": [
            {"matchUpdateTypes": ["minor", "patch"], "minimumReleaseAge": "0 hours",
             "minimumReleaseAgeBuffer": "1 day"},
            {"matchManagers": ["npm"], "minimumReleaseAge": None, "minimumReleaseAgeBuffer": None},
        ],
    },
    "jsonata_selection": {
        "extends": ["config:best-practices"],
        "packageRules": [
            {"matchJsonata": ["manager = 'npm' and updateType = 'patch'"],
             "groupName": "tools", "minimumReleaseAge": "2 days"},
            {"matchJsonata": ["datasource = 'github-tags' and currentValue = '1.2.3'"],
             "groupName": "actions"},
        ],
    },
    "equal_durations": {
        "extends": ["config:best-practices"],
        "groupName": "tools",
        "packageRules": [
            {"matchManagers": ["custom.regex"], "matchUpdateTypes": ["patch"], "groupName": None},
        ],
        "minimumReleaseAge": "3 days",
        "minimumReleaseAgeBuffer": "30 minutes",
    },
}


def prepare(fixtures):
    cases = []
    for name in sorted(FIXTURES):
        document = load((fixtures / name).read_bytes())
        source = document.get("snapshot", document)["config"]
        require(isinstance(source, str) and source.startswith("{"))
        raw = "{extends:['config:best-practices']," + source[1:]
        cases.append(dict(project=name, raw=raw))
    # Bind only the projected inputs. Manifests and releases never reach Node.
    data = json.dumps([case["raw"] for case in cases]).encode()
    require(hashlib.sha256(data).hexdigest() == POLICIES_SHA256)
    return cases


def expected(name, i):
    # Order follows the twenty pinned probes: npm runtime, npm development,
    # GitHub Actions and custom regex, with five update types per manager.
    actions = 10 <= i < 15
    if name == "manager_age":
        if actions:
            return False, "manager", 345600, "manager", 0
        if i >= 15:
            return False, "npm_preset", 259200, "repository", 7200
        if i in (2, 7):
            return False, "package_rule", 86400, "manager", 3600
        return False, "npm_preset", 259200, "manager", 3600
    if name == "age_reset":
        if i < 10:
            return False, "package_rule", 0, "package_rule", 0
        if i % 5 in (1, 2):
            return False, "package_rule", 0, "package_rule", 86400
        if actions:
            return False, "repository", 604800, "repository", 3600
        return False, "npm_preset", 259200, "repository", 3600
    if name == "equal_durations":
        return i != 17, "repository" if actions else "npm_preset", 259200, "repository", 1800
    if name == "jsonata_selection":
        if i in (2, 7):
            return True, "package_rule", 172800, "default", 1800
        grouped = actions
    elif name == "group_reset":
        grouped = i in (7, 11, 12, 13, 16, 17)
    else:
        grouped = FIXTURES[name] == "global" or i < 10
    return grouped, "default" if actions else "npm_preset", 0 if actions else 259200, "default", 1800


def check_fixture(name, facts):
    equal(facts["inspection"], dict(schema=1, full_config_supported=False, holds=["best_practices"],
                                    root_overrides=0, rule_overrides=0, custom_managers=0))
    if name == "manager_age":
        checks = facts["checks"]
        equal([row["effective_seconds"] for row in checks],
              [262800, 262800, 90000, 262800] + [0] * 6)
        equal([row["missing_timestamp_pending"] for row in checks], [True] * 4 + [False] * 6)
    ages = facts["ages"]
    rows = facts["decisions"]
    require(len(ages) == len(rows) == 20)
    for i, (age, decision) in enumerate(zip(ages, rows, strict=True)):
        actions = 10 <= i < 15
        grouped, age_source, seconds, buffer_source, buffer = expected(name, i)
        # A configured buffer remains visible even when a zero age disables it.
        effective = seconds + buffer if seconds else 0
        equal(decision, [actions, True, True, grouped, False, True, effective])
        equal(age["age_source"], age_source)
        equal(age["buffer_source"], buffer_source)
        equal(age["buffer_seconds"], buffer)
        equal(age["age_seconds"], seconds)
        equal(age["effective_seconds"], effective)


def run(root, binary):
    cases = prepare(ROOT / "fixtures")
    regressions = [dict(project=name, raw=json.dumps(policy)) for name, policy in REGRESSIONS.items()]
    reference = capture(root, cases + regressions)
    report = summarize(binary, cases, reference)
    report["regressions"] = summarize(binary, regressions, reference)
    return dict(revision=REVISION, **report)


def summarize(binary, cases, reference):
    grouped = 0
    probes = 0
    for case in cases:
        name = case["project"]
        facts = reference[name]
        check_fixture(name, facts)
        groups = compare_inspections(binary, case, facts)
        probes += len(groups)
        grouped += sum(row["grouped"] for row in groups)
    return dict(fixtures=len(cases), age_probes=probes,
                group_probes=probes, grouped=grouped, differences=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except Exception:
        sys.exit("best practices fixture comparison failed or unavailable")
