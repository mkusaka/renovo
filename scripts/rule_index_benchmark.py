"""Compare paired plan reports with many independent literal package rules."""
import argparse
import json
from benchmark import benchmark


def fixture(count, rules):
    # Same-version catalogs exclude the cost of downstream patch generation.
    # Candidate policies are still evaluated before release selection.
    packages = {f"dep-{i}": "1.0.0" for i in range(count)}
    config = {"packageRules": [
        {"matchPackageNames": [f"dep-{i}"], "matchManagers": ["npm"],
         "groupName": "even" if i % 2 == 0 else "odd"}
        for i in range(rules)
    ]}
    return json.dumps({
        "files": {"package.json": json.dumps({"dependencies": packages})},
        "releases": {"npm:" + name: [pin] for name, pin in packages.items()},
        "config": json.dumps(config),
    }).encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before")
    parser.add_argument("after")
    parser.add_argument("--count", type=int, default=1024)
    parser.add_argument("--runs", type=int, default=2)
    args = parser.parse_args()
    if not 1 <= args.count <= 4096 or args.runs < 1:
        parser.error("expected 1–4096 dependencies and at least one repeat")
    for rules in (0, args.count):
        data = fixture(args.count, rules)
        old, new = [benchmark(binary, data, args.runs) for binary in (args.before, args.after)]
        if old["report_sha256"] != new["report_sha256"]:
            parser.exit(1, "Different plan reports.\n")
        print(json.dumps(dict(dependencies=args.count, rules=rules, before=old, after=new)))


if __name__ == "__main__":
    main()
