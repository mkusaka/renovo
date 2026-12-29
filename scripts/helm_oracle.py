"""Replay pinned Helm indexes against Renovate and an offline Renovo CLI."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile

from compare import REVISION, load, require
from groups_oracle import verify

# The checkout verifier covers executable sources. Bind fixture bytes separately.
INDEXES = {
    "index.yaml": (
        "170219d3ad0bb12e7b7a4a95a00184cfab9b825dbc03f5fe53aa2676727995d4",
        {"acs-engine-autoscaler": 12, "aerospike": 11, "airflow": 39, "ambassador": 27},
    ),
    "index_blank-digest.yaml": (
        "ff2764688492ec328c0cc0751a1c568379482cca1f1b5b9c43015bab94811500",
        {"blank-digest": 1},
    ),
    "index_emptypackage.yaml": (
        "c38650abc7f499b11c95e722efd123ca163b04253590138d6ee373eb9c56570b",
        {"aerospike": 0, "ambassador": 1},
    ),
}
PROBE = """
import { readFileSync } from 'node:fs';
import { parseSingleYaml } from './lib/util/yaml.ts';
import { HelmRepository } from './lib/modules/datasource/helm/schema.ts';
const indexes = JSON.parse(readFileSync(0, 'utf8'));
const result = {};
for (const [id, text] of Object.entries(indexes)) {
  const charts = parseSingleYaml(text, { customSchema: HelmRepository });
  result[id] = Object.fromEntries(Object.entries(charts).map(([chart, entry]) =>
    [chart, entry.releases.map(release => release.version)]));
}
console.log(JSON.stringify(result));
"""


def inputs(root):
    verify(root)
    docs = {}
    for name, (digest, _) in INDEXES.items():
        path = root / "lib/modules/datasource/helm/__fixtures__" / name
        require(path.is_file() and not path.is_symlink() and path.stat().st_size <= 1 << 20)
        raw = path.read_bytes()
        require(hashlib.sha256(raw).hexdigest() == digest)
        docs[name] = raw.decode()
    return docs


def reference(root, docs):
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(docs).encode(), capture_output=True, check=True, timeout=120,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    return load(proc.stdout)


def compare(binary, docs, observed):
    require(set(docs) == set(observed) == set(INDEXES))
    cases = []
    for name, (digest, counts) in INDEXES.items():
        rows = observed[name]
        # Renovate's LooseRecord omits an explicitly empty release list.
        require(isinstance(rows, dict) and set(rows) == {k for k, n in counts.items() if n})
        for chart, count in counts.items():
            versions = rows.get(chart, [])
            require(isinstance(versions, list) and len(versions) == count)
            require(all(isinstance(v, str) and v for v in versions))
            require(len(set(versions)) == count)
            proc = subprocess.run(
                [binary, "releases-for", "helm", chart], input=docs[name].encode(),
                capture_output=True, check=True, timeout=15, env={},
            )
            require(json.loads(proc.stdout) == sorted(versions))
            cases.append((digest, chart, sorted(versions)))
    return dict(revision=REVISION, indexes=len(docs), cases=len(cases),
                versions=sum(len(v) for _, _, v in cases),
                projection_sha256=hashlib.sha256(json.dumps(cases, separators=(",", ":")).encode()).hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/release/renovo")
    args = parser.parse_args()
    try:
        docs = inputs(args.root)
        print(json.dumps(compare(args.binary, docs, reference(args.root, docs)), sort_keys=True))
    except (OSError, ValueError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("Helm reference verification failed")


if __name__ == "__main__":
    main()
