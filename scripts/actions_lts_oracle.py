"""Compare every pinned Node LTS boundary with the upstream release filter."""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

from compare import REVISION, load, require
from groups_oracle import verify

FILE = ".github/workflows/runtime.yml"
SCHEDULE = "lib/data/node-js-schedule.json"
PROBE = """
import {readFileSync} from 'node:fs';
import {Settings} from 'luxon';
import node from './lib/modules/versioning/node/index.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
Settings.defaultZone='utc';
const matches = JSON.parse(readFileSync(0,'utf8')).map(([current,target,now,ignoreUnstable]) => {
  Settings.now=()=>now*1000;
  const catalog = [{version:current},{version:target}];
  const kept=filterVersions({ignoreUnstable},current,target,catalog,node);
  return kept.map(item=>item.version);
});
console.log(JSON.stringify({matches}));
"""


def cases(root):
    verify(root)
    # The shared verifier checks TypeScript. Also bind the imported schedule data.
    with tarfile.open(root / "renovate.tgz") as archive:
        entry = archive.getmember(f"renovate-{REVISION}/{SCHEDULE}")
        require(entry.isfile() and entry.size < 100_000)
        data = archive.extractfile(entry).read()
    require(data == (root / SCHEDULE).read_bytes())
    table = load(data)
    result = []
    for label, schedule in table.items():
        if "." in label:
            continue
        target = label.removeprefix("v") + ".0.0"
        if "lts" not in schedule:
            result.append(("3.0.0", target, 2_000_000_000, True, False))
            continue
        utc = datetime.strptime(schedule["lts"], "%Y-%m-%d").replace(tzinfo=timezone.utc)
        for delta in (-1, 0, 1):
            result.append(("3.0.0", target, int(utc.timestamp()) + delta, True, delta > 0))
    require(len(result) == 50)
    result.extend([
        ("22.0.0", "24.0.0", 1_761_609_601, True, True),
        ("22.0.0", "25.0.0", 1_761_609_601, True, False),
        ("22.0.0", "99.0.0", 2_000_000_000, True, False),
        ("22.0.0", "99.0.0", 2_000_000_000, False, True),
        ("23.0.0", "23.1.1", 1_761_609_601, True, True),
        ("23.0.0", "25.0.0", 1_761_609_601, True, False),
    ])
    return result


def replay(root, binary):
    rows = cases(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        input=json.dumps([row[:4] for row in rows]).encode(), check=True, timeout=150, capture_output=True,
    )
    with tempfile.TemporaryDirectory() as work:
        for (current, target, now, ignore, selected), result in zip(rows, load(proc.stdout)["matches"], strict=True):
            require(result == ([target] if selected else []))
            source = f"""jobs:
  build:
    steps:
      - uses: actions/setup-node@{'a1' * 20}
        with:
          node-version: '{current}'
"""
            inputs = dict(config=json.dumps({"ignoreUnstable": ignore}), files={FILE: source}, time=dict(now=now),
                          releases={"github-releases:actions/node-versions": [current, target + "-1"]})
            command = subprocess.run([binary, "plan"], env={}, cwd=work, timeout=30, check=True,
                                     input=json.dumps(inputs).encode(), capture_output=True)
            plan = load(command.stdout)
            require(plan["dependencies"] == 1 and not plan["warnings"])
            groups = plan["groups"]
            require(len(groups) == int(selected))
            if selected:
                job, = groups[0]["jobs"]
                update, = job["updates"]
                require(update["next"] == target and update["dep"]["name"] == "actions/node-versions")
    return dict(revision=REVISION, cases=len(rows), lts_starts=13)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("Node LTS reference verification failed")


if __name__ == "__main__":
    main()
