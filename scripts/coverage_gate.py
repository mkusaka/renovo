"""Check aggregate production-source coverage without publishing filenames."""
import json
from pathlib import Path
import sys

FLOORS = {"lines": 85, "functions": 85, "regions": 80}
REQUIRED = ("planner", "main", "budget", "isolation", "dispatch", "lockfile",
            "workspace", "providers", "publish", "scm", "protocol", "protocol/client",
            "isolation/channel", "isolation/paired", "registry/identity", "sandbox/worker",
            "snapshot", "unique_json", "reconcile/dashboard/github")


def unique(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise ValueError("duplicate coverage field")
    return fields


def read_report(path):
    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def measure(report, source_root):
    root = source_root.resolve()
    totals = {key: [0, 0] for key in FLOORS}
    seen = set()
    required = {root / f"{name}.rs" for name in REQUIRED}
    dataset, = report["data"]
    for entry in dataset["files"]:
        name = Path(entry["filename"]).resolve()
        if name.suffix != ".rs" or not name.is_relative_to(root):
            continue
        if name in seen:
            raise ValueError("duplicate coverage")
        seen.add(name)
        for metric, aggregate in totals.items():
            evidence = entry["summary"][metric]
            covered, count = evidence["covered"], evidence["count"]
            if type(covered) is not int or type(count) is not int or not 0 <= covered <= count:
                raise ValueError("bad counters")
            if name in required and metric == "lines" and not covered:
                raise ValueError("missing boundary coverage")
            aggregate[0] += covered
            aggregate[1] += count
    if not required <= seen or any(not n for _, n in totals.values()):
        raise ValueError("missing coverage")
    return totals


def summarize(totals):
    rows = ["| Metric | Covered | Total | Percent | Minimum |",
            "|---|---:|---:|---:|---:|"]
    ok = True
    for metric, floor in FLOORS.items():
        covered, count = totals[metric]
        ok &= covered * 100 >= floor * count
        rows.append(f"| {metric} | {covered} | {count} | {100 * covered / count:.2f}% | {floor}% |")
    return "\n".join(rows), ok


def main():
    try:
        summary, passed = summarize(measure(read_report(Path(sys.argv[1])), Path("src")))
    except (IndexError, OSError, TypeError, ValueError, KeyError, OverflowError, RuntimeError):
        sys.exit("Invalid or incomplete LLVM coverage report")
    print(summary, flush=True)
    if not passed:
        sys.exit("Source coverage below minimum")


if __name__ == "__main__":
    main()
