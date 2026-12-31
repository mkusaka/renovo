#!/usr/bin/env python3
"""Compare canonical floating action tags and record intentional precision holds."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from ecosystem_literal_oracle import PROBE
from groups_oracle import verify

# Expected results are literal observations from the fixed upstream lookup,
# not abbreviated or synthesized tags. The last column is the narrower
# ordinary native write policy (None is a deliberate hold).
CASES = (
    ("v1", ["v1","v1.2.3","v2","v2.1","v2.1.0"], ["v2"], ["v2"]),
    ("v1", ["v1.0.0","v1.1.0","v2.0.0"], ["v2.0.0"], ["v2.0.0"]),
    ("v1", ["v1","v2.0.0"], ["v2.0.0"], ["v2.0.0"]),
    ("v1.2", ["v1.2","v1.2.3","v1.3","v1.3.1","v2","v2.0","v2.0.1"],
     ["v1.3","v2.0"], ["v1.3","v2.0"]),
    ("v1.2", ["v1.2.3","v1.3.1","v2.0.1"], ["v1.3.1","v2.0.1"], ["v1.3.1","v2.0.1"]),
    ("1", ["1","1.2.3","2","2.1.0"], ["2"], ["2"]),
    ("v0", ["v0","v0.1.0","v1","v1.0.0"], ["v1"], ["v1"]),
    ("v0.2", ["v0.2","v0.2.3","v0.3","v0.3.0","v1.0","v1.0.0"],
     ["v0.3","v1.0"], ["v0.3","v1.0"]),
    ("v1", [], [], []),
    ("v1", ["v1.1.0"], [], []),
    ("v1", ["v1","v2","v3.0.0"], ["v3.0.0"], ["v3.0.0"]),
    ("v1.2", ["v1.2","v1.3","v2.0.0"], ["v1.3","v2.0.0"], ["v1.3","v2.0.0"]),
    ("v1.2", ["v2"], ["v2"], None),
    ("v1.2", ["v2","v2.1.0"], ["v2.1.0"], ["v2.1.0"]),
    ("v1.2.3", ["v2"], ["v2"], None),
    ("v1.2.3", ["v2","v2.0.0"], ["v2.0.0"], ["v2.0.0"]),
    ("v1.2", ["v1.3","v2"], ["v1.3","v2"], None),
    ("v1", ["v2.1","v2.1.2"], ["v2.1"], ["v2.1"]),
    ("v1.2", ["v2.1"], ["v2.1"], ["v2.1"]),
    ("v1", ["v1.1","v1.2.3"], [], []),
    ("v1.2", ["v1.2.4"], [], []),
    ("v1", ["2.0.0","v2"], ["v2"], None),
)

FILE = ".github/workflows/fixture.yml"


def capture(root):
    verify(root)
    rows = [["github-actions","github-tags","github-actions","example/fixture",current,releases]
            for current,releases,_,_ in CASES]
    with TemporaryDirectory() as home:
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            env={"PATH":os.environ["PATH"],"HOME":home,"LOG_LEVEL":"fatal",
                 "RENOVATE_X_IGNORE_RE2":"true"},
            input=json.dumps(rows).encode(),capture_output=True,check=True,timeout=120)
    require(load(result.stdout) == {"rows":[[sorted(expected),int(not releases)]
                                          for _,releases,expected,_ in CASES]})


def replay(binary):
    accepted = held = 0
    for current,releases,_,expected in CASES:
        for command,config in (("plan-evidence",{"versioning":"github-actions"}),
                               ("plan-renovate-defaults",{})):
            request = dict(config=json.dumps(config),files={
                FILE:f"jobs:\n  demo:\n    steps:\n      - uses: example/fixture@{current}\n"},
                releases={"github-tags:example/fixture":releases})
            proc = subprocess.run([binary,command],env={},input=json.dumps(request).encode(),
                                  capture_output=True,timeout=30)
            if expected is None:
                require(proc.returncode != 0 and not proc.stdout)
                held += 1
                continue
            require(proc.returncode == 0 and not proc.stderr)
            report=load(proc.stdout)
            require(report["dependencies"]==1 and report["complete"]==bool(releases))
            updates=[u for g in report["groups"] for j in g["jobs"] for u in j["updates"]]
            require(all(u["dep"]["current"]==current and u["next"] in releases for u in updates))
            require(sorted(u["next"] for u in updates)==sorted(expected))
            require(len(report["warnings"])==int(not releases))
            accepted += 1
    require((accepted,held)==(36,8))
    return dict(native_matches=accepted,intentional_holds=held)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path)
    args=parser.parse_args()
    try:
        capture(args.root.resolve(strict=True))
        report=dict(revision=REVISION,upstream=len(CASES))
        if args.binary:
            report.update(replay(args.binary.resolve(strict=True)))
        print(json.dumps(report,sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        parser.exit(1,"GitHub Actions floating tag comparison failed\n")


if __name__=="__main__":
    main()
