"""Offline Pi source reference for the bounded Node 24 LTS catalog.

The dates and versions are from the checked distribution ChangeLog. Only
that train changes; the engine baseline and twelve other fixture lookups
remain synthetic. No registry request, project execution or installation.
"""
import argparse
from copy import deepcopy
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile

from best_practices_oracle import PI, equal
from compare import REVISION, load, require
from original_complete_tree_candidates_native_oracle import CATALOG_SHA, fixture
from original_complete_tree_full_fixture import REMAINING_SHA, checked
from original_complete_tree_literals_native_oracle import SOURCE_SHA as LITERAL_SHA
from original_complete_tree_source_oracle import (
    PROBE, TREE_SHA, replay_complete_tree_membership, verify,
)

SCENARIO = "pi_node24_lts_through_24_22_3"
BRANCH = "renovate/node-24.x"
PATH = ".node-version"
CURRENT, TARGET = "24.19.0", "24.22.3"
DIST = "node-v24.22.3-linux-x64"
ARCHIVE_SHA = "4f2b175a6d53a5c617a80dba2676238a0688cef28c6da4eba35c7d844e66fcfb"
VERSIONS = [CURRENT, "24.20.0", "24.21.0", "24.22.0", "24.22.1", "24.22.2", TARGET]


def sha(data):
    return hashlib.sha256(data).hexdigest()


def release_rows(archive, node):
    # Read two exact regular entries, never unpack the distribution or
    # run it against a project. Node hosts only the pinned source worker.
    with archive.open("rb") as raw:
        equal(hashlib.file_digest(raw, "sha256").hexdigest(), ARCHIVE_SHA)
        raw.seek(0)
        with tarfile.open(fileobj=raw, mode="r:xz") as package:
            log = package.getmember(f"{DIST}/CHANGELOG.md")
            exe = package.getmember(f"{DIST}/bin/node")
            require(log.isfile() and exe.isfile())
            changelog = package.extractfile(log).read()
            with node.open("rb") as binary:
                expected = hashlib.file_digest(package.extractfile(exe), "sha256")
                equal(expected.hexdigest(), hashlib.file_digest(binary, "sha256").hexdigest())
    rows = []
    for line in changelog.decode().splitlines():
        if not line.startswith("## "):
            continue
        match = re.match(r"^## (\d{4}-\d\d-\d\d), Version ([\d.]+) 'Krypton' \(LTS\), ", line)
        require(match is not None)
        date, label = match.groups()
        rows.append(dict(version="v" + label, date=date, lts="Krypton"))
        if label == CURRENT:
            break
    rows.reverse()
    equal([row["version"] for row in rows], ["v" + label for label in VERSIONS])
    return rows, sha(changelog)


# Same date-only schema and conversion functions as the upstream
# NodeVersionDatasource. No index.json is fetched and no publication
# time finer than the ChangeLog date is claimed.
NORMALIZE = r"""
import { readFileSync } from 'node:fs';
import { Settings } from 'luxon';
import { NodeReleases } from './lib/modules/datasource/node-version/schema.ts';
import { asTimestamp } from './lib/util/timestamp.ts';
const { now, rows } = JSON.parse(readFileSync(0, 'utf8'));
Settings.now = () => now * 1000;
const releases = NodeReleases.parse(rows).map(({ version, date, lts }) => ({
  version, releaseTimestamp: asTimestamp(date), isStable: lts !== false,
}));
console.log(JSON.stringify({ releases }));
"""


def source_case(root, node, rows):
    catalog = fixture("catalogs.reference.json", CATALOG_SHA)["results"][PI]
    now = catalog["now"]
    run = subprocess.run(
        [node, "--permission", "--allow-fs-read=.", "--input-type=module", "-e", NORMALIZE],
        cwd=root, env={"TZ": "UTC", "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"},
        input=json.dumps(dict(now=now, rows=rows)).encode(), capture_output=True,
        timeout=60, check=True,
    )
    releases = load(run.stdout)["releases"]
    equal(releases, [dict(version=row["version"], isStable=True,
                          releaseTimestamp=row["date"] + "T00:00:00.000Z") for row in rows])

    case, = [deepcopy(c) for c in catalog["cases"] if c["name"] == "common_currents"]
    case["name"] = SCENARIO
    equal(len(case["responses"]), 13)
    source, = [r["response"] for r in case["responses"] if r["key"] == "node-version|node"]
    baseline, current = source["releases"]
    equal([baseline["version"], current["version"]], ["v22.18.0", "v" + CURRENT])
    source["releases"] = [baseline, *releases]
    raw = json.dumps(case["responses"], sort_keys=True, ensure_ascii=False,
                     separators=(",", ":")).encode()
    case["response_catalogs_sha256"] = sha(raw)
    return now, case


def replay(root, node, paths, files, now, case):
    with tempfile.TemporaryDirectory(prefix="renovo-node24-source-") as dirname:
        directory = Path(dirname)
        for name, body in files.items():
            destination = directory / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(body.encode())
        probe = directory / ".node24-probe.json"
        probe.write_text(json.dumps(dict(
            dir=dirname, config=files["renovate.json5"], allFiles=sorted(paths),
            captured=sorted(files), now=now, collectArtifacts=True,
            catalogCases=[dict(name=case["name"], responses=case["responses"])],
        )))
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={dirname}",
             f"--allow-fs-write={dirname}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "LOG_LEVEL": "fatal",
                           "RENOVATE_X_IGNORE_RE2": "true", "ORIGINAL_COMPLETE_TREE_INPUT": str(probe)},
            timeout=180, capture_output=True,
        )
        if run.returncode:
            raise ValueError(run.stderr.decode(errors="replace")[-2000:])
        result = load(run.stdout)
        require(all((directory / name).read_bytes() == body.encode()
                    for name, body in files.items()))
    return result

def single(items, key, value):
    row, = [r for r in items if r[key] == value]
    return row


def check_report(result, files):
    # Require the same complete matching/extraction and lookup policy.
    # Only one extra branch and one changed engine resolution are expected;
    # record the original report unmodified, including every other hold.
    old = fixture("literal-artifacts.reference.json", LITERAL_SHA)["results"][PI]
    for key in ("matched", "missing_content_matches", "catalog_count", "files",
                "inventory", "pre_lookup_policy"):
        equal(result[key], old[key])
    require(not result["actual_external_verified"] and not result["artifact_complete"]
            and not result["executable"])
    prior = single(old["branch_witness"], "scenario", "common_currents")
    report, = result["branch_witness"]
    equal(report["scenario"], SCENARIO)
    equal(replay_complete_tree_membership(report), [0, 0, 0])
    equal([len(report["observed"]), len(report["flattened"]), len(report["branches"])],
          [30, 8, 5])
    branch = single(report["branches"], "name", BRANCH)
    equal([branch[k] for k in ("group", "slug", "auto", "platform", "mode",
                               "minimum_group_size", "pending", "node_runtime_constraint")],
          [None, None, True, False, "pr", 1, False, TARGET])
    member, = branch["members"]
    flat = single(report["flattened"], "source_branch_name", BRANCH)
    equal({k: flat[k] for k in member}, member)
    equal([member[k] for k in ("manager", "file", "dep_type", "name", "type", "bucket",
                               "current_value", "current_version", "release", "value",
                               "datasource", "source_url", "pending_versions", "lockfile_update")],
          ["nodenv", PATH, None, "node", "minor", "non-major", CURRENT, "v" + CURRENT,
           "v" + TARGET, TARGET, "node-version", "https://github.com/nodejs/node", [], False])
    witness = single(report["source_literal_artifact_witness"], "branch", BRANCH)
    require(witness["source_literal_sequence_complete"] and not witness["lock_worker_executed"]
            and not witness["actual_registry_verified"] and not witness["artifact_complete"]
            and not witness["executable"])
    step, = witness["steps"]
    edit, = witness["changed_files"]
    equal(files[PATH], CURRENT + "\n")
    equal(edit, dict(path=PATH, before_sha256=sha(files[PATH].encode()),
                     after_sha256=sha((TARGET + "\n").encode()), contents=TARGET + "\n"))
    equal([step[k] for k in ("file", "status", "new_value", "before_sha256", "after_sha256")],
          [PATH, "changed", TARGET, edit["before_sha256"], edit["after_sha256"]])

    # Project out only the validated delta. All four older branches, literal
    # sequences, engine update lists and all 13 lookup calls must still match.
    rest = deepcopy(report)
    rest["scenario"] = "common_currents"
    rest["branches"].remove(branch)
    rest["flattened"].remove(flat)
    rest["source_literal_artifact_witness"].remove(witness)
    nodenv = single(rest["observed"], "manager", "nodenv")
    update, = nodenv["updates"]
    equal([update[k] for k in ("type", "release", "value", "pending")],
          ["minor", "v" + TARGET, TARGET, False])
    nodenv["updates"] = []
    engine, = [row for row in rest["observed"]
               if row["manager"] == "npm" and row["name"] == "node"]
    equal([engine["file"], engine["source_current"], engine["updates"]],
          ["package.json", "v" + TARGET, []])
    engine["source_current"] = "v" + CURRENT
    try:
        equal(rest, prior)
    except ValueError as error:
        changed = sorted(k for k in rest.keys() | prior.keys() if rest.get(k) != prior.get(k))
        raise ValueError(f"original source outside bounded Node 24 delta: {changed}") from error
    return report


def capture(root, tree, public, archive, node):
    verify(root)
    source, paths, files = checked(tree, public)[PI]
    rows, log_sha = release_rows(archive, node)
    now, case = source_case(root, node, rows)
    result = replay(root, node, paths, files, now, case)
    report = check_report(result, files)
    return dict(
        schema=1, revision=REVISION, project=PI, source_commit=source["commit"],
        source_tree=source["tree"], source_blobs=len(files), tree_fixture_sha256=TREE_SHA,
        remaining_fixture_sha256=REMAINING_SHA, catalog_baseline_sha256=CATALOG_SHA,
        literal_baseline_sha256=LITERAL_SHA, distribution=DIST, archive_sha256=ARCHIVE_SHA,
        changelog_sha256=log_sha, changelog_rows=rows, date_resolution="utc_day",
        exact_release_time_verified=False, engine_22_baseline_synthetic=True,
        synthetic_release_catalog=True, actual_registry_verified=False,
        complete_registry_history=False, runtime_verified=False, artifact_complete=False,
        executable=False, remote_stage=False, scenario=SCENARIO, catalog=case, source_report=report,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("reference-root", "tree-json", "public-root", "archive", "node"):
        parser.add_argument("--" + arg, required=True, type=Path)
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
        with a.output.open("xb") as target:
            target.write(gzip.compress(raw, mtime=0))
    print(json.dumps(dict(
        uncompressed_sha256=sha(raw), catalog_sha256=record["catalog"]["response_catalogs_sha256"],
        source_branches=len(record["source_report"]["branches"]), selected_branch=BRANCH,
        source_literal_files=[PATH], runtime_verified=False, actual_registry_verified=False,
    )))


if __name__ == "__main__":
    main()
