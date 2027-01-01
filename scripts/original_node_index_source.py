"""Pinned node-version response mapping and three inert full-tree source runs.

The original six rows are the upstream test fixture, not a live index.
The Pi rows add seven known distribution ChangeLog entries. Two synthetic
controls change one field each, not the project or any other datasource.
"""
import argparse
from copy import deepcopy
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from best_practices_oracle import PI, equal
from compare import REVISION, load, require, unique
from original_complete_tree_candidates_native_oracle import fixture
from original_complete_tree_full_fixture import checked
from original_complete_tree_source_oracle import PROBE, replay_complete_tree_membership, verify
from original_pi_node24_native import SOURCE_SHA
from original_pi_node24_source import (
    ARCHIVE_SHA, BRANCH, CURRENT, PATH, TARGET, release_rows, single,
)

INDEX = "lib/modules/datasource/node-version/__fixtures__/index.json"
INDEX_SHA = "43eb79526e33d0ccd4ea9cea04a2d6436278d50c13e69a95289dc96b3631489f"
REGISTRY = "https://nodejs.org/dist"
SOURCE = "https://github.com/nodejs/node"
FIXTURE = "upstream_six"
TRAIN = "pi_index_with_archived_lts"
STABILITY = "synthetic_latest_non_lts"
RECENCY = "synthetic_latest_recent"
KEY = "node-version|node"

# Keep the actual datasource, schema and timestamp mapping. The HTTP
# boundary returns only the supplied in-memory array. The cache callback
# is in-memory too; no external lookup or source-tree write is required.
DATASOURCE = r"""
import { readFileSync } from 'node:fs';
import { Settings } from 'luxon';
import { NodeVersionDatasource } from './lib/modules/datasource/node-version/index.ts';
import { NodeReleases } from './lib/modules/datasource/node-version/schema.ts';
const { now, cases, registry } = JSON.parse(readFileSync(0, 'utf8'));
Settings.defaultZone = 'utc';
Settings.now = () => now * 1000;
const records = [];
for (const { name, body } of cases) {
  const keys = [], routes = [];
  const ds = new NodeVersionDatasource();
  ds.cached = async (options, fn) => {
    keys.push([options.key, options.fallback]);
    return await fn({});
  };
  ds.http.getJson = async (url, options, schema) => {
    if (String(url) !== registry + '/index.json' || schema !== NodeReleases) {
      throw Error('unexpected Node fixture lookup');
    }
    routes.push(String(url));
    return { body: schema.parse(JSON.parse(body)) };
  };
  const defaults = ds.getDefaultRegistryUrls('node');
  const data = await ds.getReleases({packageName: 'node', registryUrl: defaults[0]});
  records.push({ name, defaults, keys, routes, versioning: ds.defaultVersioning, data });
}
console.log(JSON.stringify({records}));
"""


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def body(rows):
    return json.dumps(rows, ensure_ascii=False, separators=(",", ":"))


def inputs(root, archived):
    raw = (root / INDEX).read_bytes()
    equal(sha(raw), INDEX_SHA)
    six = json.loads(raw, object_pairs_hook=unique)
    equal([row["version"] for row in six],
          ["v16.9.0", "v16.0.0", "v14.17.6", "v14.15.0", "v14.14.0", "v14.0.0"])
    equal([r["version"] for r in six if "date" not in r], ["v16.0.0"])
    train = list(reversed(archived)) + six
    equal([len(train), train[0]["version"], train[0]["lts"]], [13, "v" + TARGET, "Krypton"])
    unstable = deepcopy(train)
    unstable[0]["lts"] = False
    recent = deepcopy(train)
    recent[0]["date"] = "2026-12-30"
    return {
        FIXTURE: raw.decode(),
        TRAIN: body(train),
        STABILITY: body(unstable),
        RECENCY: body(recent),
    }


def source(root, node, probe, payload, directory=None):
    args = [node, "--permission", "--allow-fs-read=."]
    env = {"PATH": os.environ["PATH"], "TZ": "UTC", "LOG_LEVEL": "fatal",
           "RENOVATE_X_IGNORE_RE2": "true"}
    data = body(payload).encode()
    if directory is not None:
        path = directory / ".node-index-probe.json"
        path.write_bytes(data)
        args.extend([f"--allow-fs-read={directory}", f"--allow-fs-write={directory}"])
        env["ORIGINAL_COMPLETE_TREE_INPUT"] = str(path)
        data = b""
    run = subprocess.run([*args, "--input-type=module", "-e", probe],
                         input=data, cwd=root, env=env, capture_output=True, timeout=180)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    return load(run.stdout)


def mapped(root, node, now, raw):
    cases = [dict(name=name, body=value) for name, value in raw.items()]
    observed = source(root, node, DATASOURCE, dict(now=now, cases=cases, registry=REGISTRY))["records"]
    for record, case in zip(observed, cases, strict=True):
        releases = []
        for entry in json.loads(case["body"], object_pairs_hook=unique):
            stamp = entry["date"] + "T00:00:00.000Z" if "date" in entry else None
            releases.append(dict(version=entry["version"], isStable=entry["lts"] is not False,
                                 releaseTimestamp=stamp))
        equal(record, dict(name=case["name"], defaults=[REGISTRY], keys=[[REGISTRY, True]],
                           routes=[REGISTRY + "/index.json"], versioning="node",
                           data=dict(homepage="https://nodejs.org", sourceUrl=SOURCE,
                                     registryUrl=REGISTRY, releases=releases)))
    return {r["name"]: r["data"] for r in observed}


def replay(root, node, paths, files, now, standard, datasources):
    # Use the unmodified extractor, lookup, branch grouping and literal worker
    # on every case. Only Node's already observed response is substituted.
    cases = []
    for name in (TRAIN, STABILITY, RECENCY):
        responses = deepcopy(standard)
        single(responses, "key", KEY)["response"] = datasources[name]
        cases.append(dict(name=name, responses=responses))
    with tempfile.TemporaryDirectory(prefix="renovo-node-index-") as tmp:
        directory = Path(tmp)
        for name, content in files.items():
            dest = directory / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(content.encode())
        result = source(root, node, PROBE, dict(
            dir=tmp, config=files["renovate.json5"], allFiles=sorted(paths),
            captured=sorted(files), now=now, collectArtifacts=True, catalogCases=cases,
        ), directory)
        require(all((directory / name).read_bytes() == content.encode()
                    for name, content in files.items()))
    return result


def siblings(report):
    # Exclude just the two consumers of the changed response and the one
    # nodenv branch; the other paths, lookup calls and holds must be exact.
    r = deepcopy(report)
    r.pop("scenario")
    r["observed"] = [row for row in r["observed"]
                     if not (row["name"] == "node" and row["manager"] in ("npm", "nodenv"))]
    for rows, key in (("branches", "name"), ("flattened", "source_branch_name"),
                      ("source_literal_artifact_witness", "branch")):
        r[rows].remove(single(r[rows], key, BRANCH))
    return r


def checked_reports(result, old):
    baseline = old["source_report"]
    prior = fixture("literal-artifacts.reference.json", old["literal_baseline_sha256"])["results"][PI]
    for key in ("matched", "missing_content_matches", "catalog_count", "files", "inventory",
                "pre_lookup_policy"):
        equal(result[key], prior[key])
    require(not any(result[k] for k in ("actual_external_verified", "artifact_complete", "executable")))
    reports = result["branch_witness"]
    equal([r["scenario"] for r in reports], [TRAIN, STABILITY, RECENCY])
    for report in reports:
        equal(replay_complete_tree_membership(report), [0, 0, 0])
        equal([len(report[k]) for k in ("observed", "flattened", "branches")], [30, 8, 5])
        equal(siblings(report), siblings(baseline))
        if report["scenario"] == TRAIN:
            equal(dict(report, scenario=baseline["scenario"]), baseline)
        row = single(report["observed"], "manager", "nodenv")
        engine, = [r for r in report["observed"] if r["name"] == "node" and r["manager"] == "npm"]
        equal([engine["file"], engine["updates"]], ["package.json", []])
        update, = row["updates"]
        chosen = update["value"]
        equal([row["file"], row["source_current"], update["release"], update["pending"]],
              [PATH, "v" + CURRENT, "v" + chosen, False])
        flat = single(report["flattened"], "source_branch_name", BRANCH)
        branch = single(report["branches"], "name", BRANCH)
        member, = branch["members"]
        equal({key: flat[key] for key in member}, member)
        equal([member["manager"], member["file"], member["value"], member["pending_versions"]],
              ["nodenv", PATH, chosen, update["pending_versions"]])
        edit, = single(report["source_literal_artifact_witness"], "branch", BRANCH)["changed_files"]
        equal(edit, dict(path=PATH, contents=chosen + "\n",
                         before_sha256=sha((CURRENT + "\n").encode()),
                         after_sha256=sha((chosen + "\n").encode())))
    return reports


def capture(root, tree, public, archive, node):
    verify(root)
    old = fixture("pi-node24-lts.reference.json", SOURCE_SHA)
    project, paths, files = checked(tree, public)[PI]
    equal([project["commit"], project["tree"], len(files), old["archive_sha256"]],
          [old["source_commit"], old["source_tree"], 20, ARCHIVE_SHA])
    archived, log_sha = release_rows(archive, node)
    equal([archived, log_sha], [old["changelog_rows"], old["changelog_sha256"]])
    raw = inputs(root, archived)
    now = old["source_report"]["now"]
    datasources = mapped(root, node, now, raw)
    result = replay(root, node, paths, files, now, old["catalog"]["responses"], datasources)
    reports = checked_reports(result, old)
    return dict(
        schema=1, revision=REVISION, project=PI, source_commit=project["commit"],
        source_tree=project["tree"], source_blobs=len(files), node24_witness_sha256=SOURCE_SHA,
        upstream_fixture_sha256=INDEX_SHA, archive_sha256=ARCHIVE_SHA, now=now,
        body_sha256={name: sha(value.encode()) for name, value in raw.items()},
        source_datasource=datasources, source_reports=reports,
        synthetic_catalogs=[TRAIN, STABILITY, RECENCY], synthetic_controls=[STABILITY, RECENCY],
        actual_registry_verified=False, complete_registry_history=False,
        project_runtime_verified=False, artifact_complete=False, executable=False, remote_stage=False,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root", "tree-json", "public-root", "archive", "node"):
        parser.add_argument("--" + name, required=True, type=Path)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path)
    mode.add_argument("--verify", type=Path)
    a = parser.parse_args()
    record = capture(a.reference_root.resolve(), a.tree_json.resolve(), a.public_root.resolve(),
                     a.archive.resolve(), a.node.resolve())
    raw = (json.dumps(record, sort_keys=True, ensure_ascii=False, indent=2) + "\n").encode()
    if a.verify:
        require(gzip.decompress(a.verify.read_bytes()) == raw)
    else:
        with a.output.open("xb") as f:
            f.write(gzip.compress(raw, mtime=0))


if __name__ == "__main__":
    main()
