"""Compare literal Go pins with a pinned Renovate checkout using synthetic inputs."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile

from compare import load, require
from groups_oracle import verify

# Seven synthetic examples covering the three Go pseudo-version encodings.
PREFIXES = ("v0.0.0-", "v1.0.0-", "v2.0.0-", "v1.3.8-0.", "v2.1.5-0.",
            "v1.8.0-rc.1.0.", "v3.9.0-beta.0.")
PROBE = """
import { readFileSync } from 'node:fs';
import { extractPackageFile } from './lib/modules/manager/gomod/extract.ts';
import { isPseudoVersion } from './lib/modules/versioning/gomod/index.ts';
const rows = [];
for (const [file, content] of Object.entries(JSON.parse(readFileSync(0, 'utf8')))) {
  for (const dep of extractPackageFile(content).deps) {
    if (dep.skipReason) throw Error('unsupported dependency');
    rows.push({file, type: dep.depType, name: dep.depName, current: dep.currentValue,
               datasource: dep.datasource, pseudo: isPseudoVersion(dep.currentValue)});
  }
}
console.log(JSON.stringify({rows}));
"""


def fixtures():
    files = {}
    for module, label in enumerate(("alpha", "beta", "gamma")):
        lines = [f"module example.invalid/{label}", "", "go 1.24",
                 f"toolchain go1.25.{module + 1}", ""]
        for i in range(14):
            if i == 1:
                lines.append("require (")
            n = 3 * i + module
            pin = (f"{PREFIXES[n]}2025010203040{n}-abcdef01234{n}"
                   if n < len(PREFIXES) else f"v1.6.{n}")
            suffix = f"/{pin[:2]}" if int(pin[1]) >= 2 else ""
            name = f"example.invalid/lib{i}{suffix}"
            indent = "require " if not i else "\t"
            comment = " // indirect" if i % 2 else ""
            lines.append(f"{indent}{name} {pin}{comment}")
        lines.extend([")", "", "exclude (", "\texample.invalid/omitted v1.0.0", ")", ""])
        files[f"{label}/go.mod"] = ("\r\n" if module == 1 else "\n").join(lines)
    return files


def reference(root, files):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(files).encode(), capture_output=True, check=True, timeout=120,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    return load(proc.stdout)["rows"]


def compare(files, rows, actual):
    require(isinstance(rows, list) and isinstance(actual, list))
    floors = set()
    kinds = Counter()
    pseudo = set()
    expected = Counter()
    for row in rows:
        file, source, name, pin = (row[k] for k in ("file", "datasource", "name", "current"))
        require(file in files and type(row["pseudo"]) is bool)
        kind = row["type"]
        if kind == "golang":
            # A compatibility floor is deliberately not an editable runtime.
            require((source, name, pin) == ("golang-version", "go", "1.24") and file not in floors)
            floors.add(file)
            continue
        if kind == "toolchain":
            require((source, name) == ("golang-version", "go") and not row["pseudo"])
        else:
            require(kind in ("require", "indirect") and source == "go")
            if row["pseudo"]:
                pseudo.add(pin)
        kinds[file, kind] += 1
        expected[file, "gomod", source, name, pin] += 1
    require(floors == set(files) and len(files) == 3)
    for file in files:
        require((kinds[file, "require"], kinds[file, "indirect"], kinds[file, "toolchain"]) == (7, 7, 1))
    require(len(pseudo) == 7 and all(any(pin.startswith(p) for pin in pseudo) for p in PREFIXES))
    observed = Counter((row["file"], row["manager"], row["datasource"], row["name"], row["current"])
                       for row in actual)
    require(expected == observed)
    return dict(files=len(files), modules=sum(n for (_, kind), n in kinds.items() if kind != "toolchain"),
                toolchains=len(floors), pseudo_versions=len(pseudo), excluded_floors=len(floors))


def replay(root, binary):
    files = fixtures()
    rows = reference(root, files)
    body = json.dumps(dict(files=files, releases={}, config="{}")).encode()
    proc = subprocess.run([binary, "extract"], input=body, capture_output=True,
                          check=True, timeout=30, env={})
    return compare(files, rows, json.loads(proc.stdout))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/release/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary), sort_keys=True))
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("Go reference verification failed")


if __name__ == "__main__":
    main()
