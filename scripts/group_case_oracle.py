"""Compare group helpers and update flags on fixed minor updates against pinned Renovate."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from compare import REVISION, compare, require
from groups_oracle import capture


def run(root, binary):
    names = ["Alpha-Core", "Beta-Thing", "other", "two", "core-core-web", "core-web", "api-ui-kit"]
    names.extend(["api-tools", "db-tools", "@org/helper", "small", "govern", "first", "second"])
    names.append("flag-probe")
    rules = [
        dict(matchDepNames=["flag-probe"], matchUpdateTypes=["@(MINOR|patch)"],
             groupName="flags major={{isMajor}} minor={{{isMinor}}} patch={{isPatch}}"),
        dict(matchDepNames=["flag-probe"], matchUpdateTypes=["!@(minor|patch)"],
             groupName="unexpected update type"),
        dict(matchDepNames=["api-tools", "db-tools"], groupName="{{lookup (split packageName '-') 1}}"),
        dict(matchDepNames=["@org/helper"], groupName='service {{{lookup (split depName "/") 1}}}'),
        dict(matchDepNames=["small"], groupName="missing:{{lookup (split packageName '-') 9}}end"),
        dict(matchDepNames=["govern"], groupName="major {{lookup (split currentValue '.') 0}}"),
        dict(matchDepNames=["first"], groupName="folder {{lookup (split packageFileDir '/') 0}}"),
        dict(matchDepNames=["second"], groupName="parent {{lookup (split parentDir '-') 1}}"),
        dict(matchDepNames=["Alpha-Core"], groupName="{{ lowercase depName }} {{uppercase manager}}"),
        dict(matchDepNames=["Beta-Thing"], groupName="{{{uppercase packageName}}} {{lowercase datasource}}"),
        dict(matchDepNames=["other", "two"], groupName="{{uppercase updateType}} {{lowercase packageFile}}"),
        dict(matchDepNames=["core-core-web", "core-web"], groupName="{{replace 'core-' '' depName}}"),
        dict(matchDepNames=["api-ui-kit"], groupName='{{{replace "-" " " packageName}}}'),
    ]
    snapshot = json.dumps(dict(
        files={"app/front-admin/package.json": json.dumps(dict(dependencies=dict.fromkeys(names, "1.0.0")))},
        config=json.dumps(dict(packageRules=rules, groupSingleUpdates=True)),
        releases={"npm:" + name: ["1.1.0"] for name in names},
    )).encode()
    reference = capture(root, snapshot)
    observed = sorted((g["name"], sorted(u["dep"]["name"] for u in g["updates"]))
                      for g in reference["groups"])
    require(observed == [("BETA-THING npm", ["Beta-Thing"]),
                         ("MINOR app/front-admin/package.json", ["other", "two"]),
                         ("alpha-core NPM", ["Alpha-Core"]),
                         ("api ui kit", ["api-ui-kit"]),
                         ("flags major= minor=true patch=", ["flag-probe"]),
                         ("folder app", ["first"]),
                         ("major 1", ["govern"]),
                         ("missing:end", ["small"]),
                         ("parent admin", ["second"]),
                         ("service helper", ["@org/helper"]),
                         ("tools", ["api-tools", "db-tools"]),
                         ("web", ["core-core-web", "core-web"])])
    require(not reference["warnings"] and compare(snapshot, reference, binary) == 0)
    return dict(revision=REVISION, groups=len(observed), updates=len(names), differences=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        sys.exit("Group case helper replay failed")
