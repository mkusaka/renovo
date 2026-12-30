"""Compare frozen Cargo literal-version controls with pinned Renovate getNewValue."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from compare import REVISION, load, normalize, require
from groups_oracle import verify
from public_cargo_locks import EXPECTED, INVENTORY, audit
from public_corpus import read_files


TARGETS = {"rustix": "1.1.8", "signal-hook": "0.4.8"}
PROBE = """
import {readFileSync} from 'node:fs';
import {api} from './lib/modules/versioning/cargo/index.ts';
const inputs = JSON.parse(readFileSync(0, 'utf8'));
console.log(JSON.stringify({values: inputs.map(input => api.getNewValue(input))}));
"""


def cases(corpus):
    inventory = load(INVENTORY.read_bytes())
    for project in sorted(EXPECTED):
        files = read_files(corpus / project, inventory[project]["files"])
        pins, _ = audit(files)
        require(pins == EXPECTED[project])
        for bump in (False, True) if pins else (False,):
            controls = []
            for _, _, name, current, _ in sorted(pins):
                controls.append((name, dict(currentValue=current, currentVersion=current,
                                            newVersion=TARGETS[name] if bump else current,
                                            rangeStrategy="bump")))
            yield files, controls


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


def compare(binary, files, controls, values):
    releases = {f"crate:{name}": [control["newVersion"]] for name, control in controls}
    expected = {
        ("cargo", "crate", name, control["currentValue"], "Cargo.toml", value)
        for (name, control), value in zip(controls, values, strict=True)
        if value != control["currentValue"]
    }
    request = dict(files=files, releases=releases, config='{"rangeStrategy":"bump"}')
    process = subprocess.run([binary, "plan"], input=json.dumps(request).encode(), env={},
                             capture_output=True, check=True, timeout=60)
    require(not process.stderr)
    report = load(process.stdout)
    require(report["dependencies"] == len(controls))
    groups, diagnostics = normalize(report, reference=False, require_checked_files=True)
    actual = [update for (_, updates), count in groups.items() for _ in range(count) for update in updates]
    require(not diagnostics and len(actual) == len(expected) and set(actual) == expected)
    return len(expected)


def run(root, corpus, binary):
    controls = list(cases(corpus))
    inputs = [control for _, rows in controls for _, control in rows]
    values = iter(capture(root, inputs))
    changes = sum(compare(binary, files, rows, [next(values) for _ in rows]) for files, rows in controls)
    return dict(revision=REVISION, cases=len(controls), comparisons=len(inputs), changes=changes)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="prepared pinned Renovate source")
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root.resolve(strict=True), args.corpus, args.binary.resolve(strict=True))))
    except (KeyError, TypeError, ValueError, OSError, RuntimeError, subprocess.SubprocessError):
        parser.exit(1, "Cargo versioning comparison failed\n")
