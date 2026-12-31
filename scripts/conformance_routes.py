#!/usr/bin/env python3
"""Plan reference rechecks from a verified baseline and an unexecuted candidate tree."""
import argparse
from collections import Counter
import json
from pathlib import Path
import sys

from provider_inventory import ROOT, SEPARATE, fixture_ids
from provider_capabilities import VERSION_TESTS
from upstream import KINDS, REVISION, checked_revision, inventory, reference_delta, reviewed, tree

# These are repository-owned evidence labels, not executable strings from an
# upstream response. A suggested route is a minimum, not a complete test set.
ROUTES = {
    "manifest-matrix": "tests/provider_matrix.rs",
    "registry-matrix": "tests/registry_matrix.rs",
    "planner-rules": "tests/planner_config.rs",
    "scope-policy": "src/isolation/lookup.rs",
    "versioning-matrix": "tests/planner_versioning.rs",
    "scm-projection": "tests/scm_projection.rs",
    "lifecycle": "tests/lifecycle.rs",
    "github-lifecycle": "tests/github_lifecycle.rs",
    "nuget-locks": "tests/nuget_locks.rs",
    "nuget-leaf": "scripts/nuget_leaf_oracle.py",
    "nuget-candidate": "scripts/nuget_lock_candidate_oracle.py",
    "cache-boundaries": "scripts/cache_scope_oracle.py",
    "full-reference": "scripts/verify_reference.sh",
    "reference-input-review": "docs/oracle.md",
    "unclassified-module-review": "docs/provider-capabilities.md",
}

for name, (test, _) in SEPARATE.items():
    ROUTES[f"manager:{name}"] = f"tests/{test}"
for name, (test, _) in VERSION_TESTS.items():
    ROUTES[f"versioning:{name}"] = test


SPECIFIC = {
    "manager/nuget": {"nuget-locks", "nuget-leaf", "nuget-candidate"},
    "datasource/helm": {"cache-boundaries"},
    "datasource/python-version": {"cache-boundaries"},
    "datasource/terraform-provider": {"cache-boundaries"},
    "platform/github": {"github-lifecycle"},
}


def changed(before, after):
    return sorted(key for key in before.keys() | after.keys() if before.get(key) != after.get(key))


def change_kind(key, before, after):
    return "added" if key not in before else "removed" if key not in after else "modified"


def module_prefix(key):
    kind, name = key.split("/", 1)
    if kind == "manager" and name.startswith("custom."):
        name = name.replace(".", "/", 1)
    return f"lib/modules/{kind}/{name}/"


def leaves(entries):
    # An ancestor's tree ID changes with its descendants. Distinguish actual
    # shared paths outside module roots from those ancestor-only changes.
    parents = set()
    for path in entries:
        parts = path.split("/")
        parents.update("/".join(parts[:i]) for i in range(1, len(parts)))
    return set(entries) - parents


def shared_module_change(original, candidate, before, after):
    if original.get("lib/modules") == candidate.get("lib/modules"):
        return False
    pref = tuple(module_prefix(key) for key in before.keys() | after.keys()
                 if key.partition("/")[0] in KINDS)
    paths = leaves(original) | leaves(candidate)
    scoped = [path for path in changed(original, candidate)
              if path in paths and path.startswith("lib/modules/")]
    # Changed root with no explainable changed leaf is a conservative hold.
    return not scoped or any(not path.startswith(pref) for path in scoped)


def known_routes(key, fixtures):
    kind, name = key.split("/", 1)
    routes = set(SPECIFIC.get(key, ()))
    if kind == "manager":
        routes.add("planner-rules")
        if name in fixtures["Manager"]:
            routes.add("manifest-matrix")
        elif name in SEPARATE:
            routes.add(f"manager:{name}")
        else:
            routes.add("unclassified-module-review")
    elif kind == "datasource":
        routes.add("scope-policy")
        routes.add("registry-matrix" if name in fixtures["Datasource"] else "unclassified-module-review")
    elif kind == "versioning":
        routes.add("versioning-matrix")
        routes.add(f"versioning:{name}" if name in VERSION_TESTS else "unclassified-module-review")
    elif kind == "platform":
        routes.update(("scm-projection", "lifecycle"))
    else:
        raise ValueError("invalid route category")
    return routes


def plan(before, after, original, candidate, fixtures):
    reviewed_rows = []
    added = Counter()
    summary = set()
    for key in changed(before, after):
        kind = key.partition("/")[0]
        if kind not in KINDS:
            continue
        if key not in before:
            # The baseline is trusted and enumerated. An addition is NOT a
            # trusted identifier; do not echo its path into instructions.
            added[kind] += 1
            summary.add("unclassified-module-review")
            continue
        routes = known_routes(key, fixtures)
        summary.update(routes)
        reviewed_rows.append(dict(module=key, change=change_kind(key, before, after),
                                  routes=sorted(routes)))
    shared = [key for key in ("lib/config", "lib/util", "lib/workers")
              if before.get(key) != after.get(key)]
    if shared_module_change(original, candidate, before, after):
        shared.append("lib/modules/shared")
    inputs = [dict(change=status, input=path) for status, path in reference_delta(original, candidate)]
    if inputs:
        summary.add("reference-input-review")
    if shared or inputs or added or reviewed_rows:
        # Scoped routes do not replace final conformance, especially when
        # execution defaults, common modules or reference dependencies change.
        summary.add("full-reference")
    if not summary <= ROUTES.keys():
        raise ValueError("unreviewed route")
    return dict(reviewed_modules=reviewed_rows, added_unreviewed=dict(sorted(added.items())),
                shared=sorted(shared), reference_inputs=inputs,
                required_routes={key: ROUTES[key] for key in sorted(summary)})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compare", required=True, type=checked_revision)
    parser.add_argument("--tree", type=Path)
    parser.add_argument("--compare-tree", type=Path)
    args = parser.parse_args()
    if args.compare_tree and not args.tree:
        parser.error("--compare-tree requires --tree")
    original = tree(REVISION, args.tree)
    before = reviewed(original)
    candidate = tree(args.compare, args.compare_tree)
    if args.compare == REVISION and candidate != original:
        raise ValueError("inconsistent same-revision captures")
    after = inventory(candidate)
    report = plan(before, after, original, candidate, fixture_ids(ROOT))
    for path in report["required_routes"].values():
        if not (ROOT / path).is_file():
            raise ValueError("missing local route evidence")
    print(json.dumps(dict(schema=1, baseline=REVISION, candidate=args.compare, **report), sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError):
        sys.exit("Could not plan safe upstream conformance routes")
