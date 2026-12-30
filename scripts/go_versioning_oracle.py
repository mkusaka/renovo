"""Compare literal Go module pins against the pinned Renovate gomod API."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from compare import REVISION, load, normalize, require
from groups_oracle import verify
from public_corpus import read_files
from public_go_sums import INVENTORY, requirements


CONTROLS = {
    "gtok": ("github.com/creack/pty", "v1.1.24", "v1.1.25"),
    "modi": ("github.com/go-git/go-git/v5", "v5.19.5", "v5.19.6"),
    "trending": ("github.com/mmcdole/gofeed/v2", "v2.0.1", "v2.0.2"),
}
PROBE = """
import {readFileSync} from 'node:fs';
import {api} from './lib/modules/versioning/gomod/index.ts';
const inputs = JSON.parse(readFileSync(0, 'utf8'));
const values = inputs.map(({current, target}) => {
  if (!api.isVersion(current) || !api.isVersion(target)) throw Error('invalid version');
  if (!api.isGreaterThan(target, current)) return current;
  return api.getNewValue({currentValue: current, currentVersion: current, newVersion: target});
});
console.log(JSON.stringify({values}));
"""


def controls(corpus):
    inventory = load(INVENTORY.read_bytes())
    for project, (module, current, target) in CONTROLS.items():
        files = read_files(corpus / project, {"go.mod": inventory[project]["files"]["go.mod"]})
        require(requirements(files["go.mod"])[module] == current)
        yield module, current, current
        yield module, current, target


def capture(root, inputs):
    verify(root)
    process = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(inputs).encode(), capture_output=True, check=True, timeout=90,
        env={"PATH": os.environ["PATH"], "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"},
    )
    values = load(process.stdout)["values"]
    require(isinstance(values, list) and len(values) == len(inputs))
    require(all(isinstance(value, str) and value for value in values))
    return values


def compare(binary, module, current, target, expected):
    manifest = f"module example.com/frozen-control\n\nrequire {module} {current}\n"
    request = dict(files={"go.mod": manifest}, releases={f"go:{module}": [target]}, config="{}")
    process = subprocess.run([binary, "plan"], input=json.dumps(request).encode(), env={},
                             capture_output=True, check=True, timeout=60)
    require(not process.stderr)
    report = load(process.stdout)
    require(report["dependencies"] == 1)
    groups, diagnostics = normalize(report, reference=False, require_checked_files=True)
    actual = [update for (_, updates), count in groups.items() for _ in range(count) for update in updates]
    wanted = [("gomod", "go", module, current, "go.mod", expected)] if expected != current else []
    require(not diagnostics and actual == wanted)
    return len(wanted)


def run(root, corpus, binary):
    from go_pseudo_oracle import run as compare_pseudo

    cases = list(controls(corpus))
    values = capture(root, [dict(current=current, target=target) for _, current, target in cases])
    changes = sum(compare(binary, *case, value) for case, value in zip(cases, values, strict=True))
    return dict(revision=REVISION, cases=len(cases), changes=changes, pseudo=compare_pseudo(root, corpus, binary))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="prepared pinned Renovate source")
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root.resolve(strict=True), args.corpus, args.binary.resolve(strict=True))))
    except (KeyError, TypeError, ValueError, OSError, RuntimeError, subprocess.SubprocessError):
        parser.exit(1, "Go versioning comparison failed\n")
