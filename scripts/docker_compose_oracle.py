"""Compare numeric image edits on three immutable Renovate Compose fixtures."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

from compare import REVISION, require
from groups_oracle import verify
from semver_oracle import probe

FILE = "docker-compose.yml"
PATHS = [FILE, "deploy/docker-compose.override.yml", "compose.prod.yaml"]
FIXTURES = {
    "1": "4a054b7970ede8d3f8218637baea3e8d15ebcb954e09b2aa50f5ec2064779a1d",
    "3": "8f71b282bc3090a441f9a2e9f21f412b1ea1f11d3e64bb97d6f01dd631d94c7d",
    "3-no-version": "ceeed53106d3265249238afc54ff1b835a5fbc845aae8548f2eb24a445477970",
}
PINS = {"node": ("10.0.0", "10.1.0"), "postgres": ("9.4.0", "9.4.1")}
CONTROLS = [
    "services:\n  local:\n    build: .\n    image: node:10.0.0\n",
    "local:\n  image: node:10.0.0\n  build:\n    context: .\n",
]
PROBE = """
import { readFileSync } from 'node:fs';
import { defaultConfig, extractPackageFile } from './lib/modules/manager/docker-compose/index.ts';
const [pattern] = defaultConfig.managerFilePatterns;
const matcher = new RegExp(pattern.slice(1,-1));
const inputs = JSON.parse(readFileSync(0,'utf8'));
const result = inputs.map(([file,source]) => {
  if (!matcher.test(file)) throw new Error('unexpected Compose path');
  const {deps} = extractPackageFile(source, file, {});
  return deps.map(d => [d.depName, d.datasource, d.currentValue, d.replaceString]);
});
console.log(JSON.stringify(result));
"""


def replay(root, binary):
    verify(root)
    folder = root / "lib/modules/manager/docker-compose/__fixtures__"
    sources = []
    for key, digest in FIXTURES.items():
        data = (folder / f"docker-compose.{key}.yml").read_bytes()
        require(hashlib.sha256(data).hexdigest() == digest)
        sources.append(data.decode())
    sources.extend(CONTROLS)
    paths = PATHS + [FILE] * len(CONTROLS)
    inputs = list(zip(paths, sources, strict=True))
    reference = probe(root, inputs, PROBE)
    releases = {"docker:" + name: [target] for name, (_, target) in PINS.items()}
    options = dict(versioning="docker", groupName="services", groupSingleUpdates=True)
    with tempfile.TemporaryDirectory() as work:
        for index, ((path, source), rows) in enumerate(zip(inputs, reference, strict=True)):
            snapshot = dict(config=json.dumps(options), files={path: source}, releases=releases)

            def run(*args):
                result = subprocess.run([binary, *args], env={}, cwd=work, timeout=30, check=True,
                                        input=json.dumps(snapshot).encode(), capture_output=True)
                return json.loads(result.stdout)

            extracted = run("extract")
            report = run("plan")
            require(not report["warnings"])
            if index >= len(FIXTURES):
                require(rows == extracted == [] and not report["groups"])
                continue
            # Six additional upstream records describe variables, untagged
            # references or labels. Keep all their original bytes.
            require(len(rows) == 8)
            literal = [row for row in rows if row[0] in PINS]
            require(literal == [[name, "docker", old, f"{name}:{old}"]
                                for name, (old, _) in PINS.items()])
            require(extracted == [dict(manager="docker-compose", datasource=kind,
                                       file=path, name=name, current=old)
                                  for name, kind, old, _ in literal])
            group, = report["groups"]
            expected = source
            for name, _, _, before in literal:
                require(source.count(before) == 1)
                expected = expected.replace(before, f"{name}:{PINS[name][1]}")
            snapshot["files"] = run("patch", group["name"])
            require(snapshot["files"] == {path: expected})
            again = run("plan")
            require(again["dependencies"] == 2 and not again["warnings"] and not again["groups"])
    return dict(revision=REVISION, files=len(FIXTURES), numeric_edits=6,
                additional_reference_rows=18, local_build_controls=len(CONTROLS))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(1, "Compose reference comparison failed\n")
