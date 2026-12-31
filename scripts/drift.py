"""Report changes on Renovate main without loading or executing its source."""
from collections import Counter
import sys
from urllib.request import urlopen

from conformance_routes import plan as conformance_plan
from provider_inventory import ROOT, fixture_ids
from upstream import REPO, REVISION, checked_revision, inventory, metadata, reference_delta, reviewed, tree


def summarize(before, after):
    counts = Counter()
    for name in before.keys() | after.keys():
        if before.get(name) != after.get(name):
            status = "added" if name not in before else "removed" if name not in after else "modified"
            category = name.split("/", 1)[0]
            if category not in {"manager", "datasource", "versioning", "platform", "lib"}:
                raise ValueError("unexpected module category")
            counts[category, status] += 1
    return counts


def file_delta(before, after):
    """Count changed TypeScript blobs without publishing unreviewed paths."""
    counts = Counter()
    for path in before.keys() | after.keys():
        if before.get(path) == after.get(path) or not path.startswith("lib/") or not path.endswith(".ts"):
            continue
        bucket = "tests" if path.endswith((".spec.ts", ".test.ts")) or "/__tests__/" in path else "other"
        status = "added" if path not in before else "removed" if path not in after else "modified"
        counts[bucket, status] += 1
    return counts


def exposure(before, after, fixtures):
    """Classify changed manager and datasource roots using reviewed local IDs."""
    counts = Counter()
    for key in before.keys() | after.keys():
        kind, _, name = key.partition("/")
        if kind not in ("manager", "datasource") or before.get(key) == after.get(key):
            continue
        covered = name in fixtures[kind.capitalize()]
        if key not in before:
            change = "added"
        elif key not in after:
            change = "removed"
        else:
            change = "modified"
        counts[kind, covered, change] += 1
    return counts


def render_exposure(before, after):
    changes = exposure(before, after, fixture_ids(ROOT))
    lines = ["| Changed roots | Matrix entry | Added | Removed | Modified |",
             "| --- | --- | ---: | ---: | ---: |"]
    for kind in ("manager", "datasource"):
        for covered in (True, False):
            counts = [str(changes[kind, covered, step]) for step in ("added", "removed", "modified")]
            lines.append("| " + " | ".join([kind, "yes" if covered else "no"] + counts) + " |")
    return "\n".join(lines)


def report():
    with urlopen(f"https://api.github.com/repos/{REPO}/commits/main", timeout=30) as response:
        head = checked_revision(metadata(response)["sha"])
    original = tree(REVISION)
    before = reviewed(original)
    current = original if head == REVISION else tree(head)
    after = inventory(current)
    counts = summarize(before, after)
    matrix = render_exposure(before, after)
    print("## Upstream module changes\n")
    print(f"Compared the reviewed pin with [Renovate {head[:12]}](https://github.com/{REPO}/compare/{REVISION}...{head}).\n")
    print("| Module tree | Added | Removed | Modified |")
    print("| --- | ---: | ---: | ---: |")
    for kind in ("manager", "datasource", "versioning", "platform", "lib"):
        row = [str(counts[kind, change]) for change in ("added", "removed", "modified")]
        print("| " + " | ".join([kind] + row) + " |")
    print("\n" + matrix)
    print("\nA matching fixture ID does not establish compatibility. Review changed managers "
          "against provider_matrix and datasources against registry_matrix. "
          "Inspect unmapped roots for new contracts or renamed adapters.")
    files = file_delta(original, current)
    print("\n| TypeScript paths in lib | Added | Removed | Modified |")
    print("| --- | ---: | ---: | ---: |")
    for bucket, title in [("tests", "Test names"), ("other", "Other names")]:
        row = [str(files[bucket, change]) for change in ("added", "removed", "modified")]
        print("| " + " | ".join([title] + row) + " |")
    inputs = list(reference_delta(original, current))
    if inputs:
        print("\n### Changed reference inputs\n")
        for status, path in inputs:
            print(f"- {status} `{path}`")
        print("\nReview the toolchain and frozen dependency installation before replaying comparisons.")
    if counts or files or inputs:
        print(f"\nReview the delta with `python3 scripts/upstream.py --compare {head}`.")
    routes = conformance_plan(before, after, original, current, fixture_ids(ROOT))
    if routes["required_routes"]:
        print("\n### Minimum affected conformance routes\n")
        print("These are local evidence paths, not instructions from upstream or a substitute for full replay.")
        for route, evidence in routes["required_routes"].items():
            print(f"- `{route}`: `{evidence}`")
        if routes["added_unreviewed"]:
            print("New modules require independent review; candidate identifiers are not replay instructions.")
    print("\nTree changes include tests and documentation. No pin has been updated.")


if __name__ == "__main__":
    try:
        report()
    except (OSError, ValueError, KeyError, TypeError):
        sys.exit("Could not verify the upstream inventory")
