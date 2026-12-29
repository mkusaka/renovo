"""Report changes on Renovate main without loading or executing its source."""
from collections import Counter
import json
import re
import sys
from urllib.request import urlopen

from upstream import REPO, REVISION, inventory, render, REPORT, tree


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


def report():
    with urlopen(f"https://api.github.com/repos/{REPO}/commits/main", timeout=30) as response:
        head = json.load(response)["sha"]
    if not re.fullmatch("[0-9a-f]{40}", head):
        raise ValueError("invalid revision")
    before = inventory(tree(REVISION))
    if render(before) != REPORT.read_text(encoding="utf-8"):
        raise ValueError("reviewed inventory mismatch")
    after = before if head == REVISION else inventory(tree(head))
    counts = summarize(before, after)
    print("## Upstream module changes\n")
    print(f"Compared the reviewed pin with [Renovate {head[:12]}](https://github.com/{REPO}/compare/{REVISION}...{head}).\n")
    print("| Module tree | Added | Removed | Modified |")
    print("| --- | ---: | ---: | ---: |")
    for kind in ("manager", "datasource", "versioning", "platform", "lib"):
        row = [str(counts[kind, change]) for change in ("added", "removed", "modified")]
        print("| " + " | ".join([kind] + row) + " |")
    if counts:
        print(f"\nReview the delta with `python3 scripts/upstream.py --compare {head}`.")
    print("\nTree changes include tests and documentation. No pin has been updated.")


if __name__ == "__main__":
    try:
        report()
    except (OSError, ValueError, KeyError, TypeError):
        sys.exit("Could not verify the upstream inventory")
