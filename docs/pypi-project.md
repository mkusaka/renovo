# PyPI project JSON for ordinary Python pins

This comparison is about a release's first upload and whether an upgrade
crosses into a deprecated release. It is separate from listing installable
versions. The existing registry inventory can list a version with an
available file even if another file was yanked.

[Source replay](../scripts/pypi_project_source.py) uses the pinned
Renovate PyPI datasource and three original managers. Each input contains
one ordinary `==X.Y.Z` pin in `requirements.txt`, `[project].dependencies`
in `pyproject.toml`, or `[packages]` in `Pipfile`. The initial request
receives the archived project JSON. The fresh request uses its compact
representation, checked against the same source schema. Both routes
must return the same releases and metadata. The worker writes its edit
only to the temporary manifest. A case with no ready update is read
again without changing the file.

| Profile | Project | Current | Fixed input |
| --- | --- | --- | --- |
| Earliest | numpy | 1.5.0 | 10 days; the first listed file of 1.5.1 was not its first upload |
| Ordinary | azure-cli-monitor | 0.1.5 | Original project |
| Age | azure-cli-monitor | 0.1.4 | 3 days; 0.1.6 has one yanked file, 0.1.7 was just uploaded |
| Latest mixed | azure-cli-monitor | 0.1.5 | Also mark the first file of 0.1.7 yanked |
| Current mixed | azure-cli-monitor | 0.1.6 | The same modified response, but current itself has a yanked file |

The last two profiles are synthetic controls. The 0.1.6 file flag is
already present in the pinned test data. None of these flags describe
the live registry. The simulated clocks are 2014-08-02 UTC for NumPy
and 2018-05-23 UTC for the Azure fixture. No package installation,
network, project code, solver, lock update, branch or publication is
involved. Neither the Simple API nor general PEP 440 parity is implied.

```sh
python3 -B scripts/pypi_project_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/pypi-project.reference.json
```

## Pinned source observations

The first attempt (`050557cb`, 05:44:52–05:44:59 UTC) stopped while
reading stdin (`EAGAIN`) before any project lookup. Switching the driver
to the asynchronous JSON stream reader used by other source checks
kept the same input, permissions and comparison rules.

Successful driver `334bb8d56eaec25067ce3d165e55a2ac359df101caef92ff71cee9e2c1039ff6`.
From 2027-01-01T05:45:22Z to 2027-01-01T05:45:29Z, the fixed project
JSON and its compact schema projection produced the same datasource
records on the initial and fresh lookup. The
[pinned record](../fixtures/pypi-project.reference.json) has SHA-256
`fb3e006f171ed55610cad74336598ae17e054159871a431d8cffc5054905ea1f`.

The three managers agreed on each profile. All 15 initial lookups and
15 fresh lookups completed. The worker edited 12 manifests; the remaining
3 had no ready edit and stayed byte-identical. The fresh lookups had
no further ready updates. Pending versions are listed separately.

| Profile | Current | Ready | Pending after replan |
| --- | --- | --- | --- |
| Earliest | 1.5.0 | 1.5.1 | None |
| Ordinary | 0.1.5 | 0.1.7 | None |
| Age | 0.1.4 | 0.1.5 | 0.1.7 |
| Latest mixed | 0.1.5 | None | None |
| Current mixed | 0.1.6 | 0.1.7 | None |

NumPy 1.5.1's earliest upload was 2010-11-18T14:16:58Z, even though
the first listed file is dated 2014-07-30T22:27:08Z. The original Azure
project marks 0.1.6 deprecated with one yanked file, not two. These
observations concern the pinned test data, not a live package feed.

## Ordinary offline input

Supply `pypi_projects` to `plan` or `patch GROUP` instead of preselecting
labels for the package. For example, to replay the Azure age decision:

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from pypi_project_native import REFERENCE, request
data = json.loads(REFERENCE.read_bytes())
case = next(c for c in data["cases"] if c["label"] == "age:pip_requirements")
print(json.dumps(request(data, case, body=data["projects"][case["project"]])))
PY
```

Each map entry is keyed by `pypi:<normalized-name>`. Its value has:

* `observed_at`: UTC epoch seconds, no later than the supplied `time.now`.
* `query`: `packageName` and its exact default project JSON `url`.
* `body`: the project JSON object, including `info.name` and `releases`.
  A compact projection with the same consumed fields works too. Each
  release needs one or more files with whole-second UTC `upload_time`
  (`YYYY-MM-DDTHH:MM:SS`) and optional boolean `yanked`. Only
  unconstrained distributions (missing or null `requires_python`) are
  in this scope.

The current pin must be present; all labels must be canonical numeric
triples. Supply one project per direct dependency. The single-pin tests
below cover one declaration; [the paired comparison](pypi-project-multiple.md)
covers two in one manifest. Supported files are plain `requirements.txt`,
`Pipfile` with only the packages table, or `pyproject.toml` with only the
project table, dependencies and an optional name. No markers, extras, index flags,
source URL selectors, secondary release/time/source overrides or Python
lock updates are involved.

The observation supplies the **earliest** file timestamp and the default
30-minute age buffer for that manager. Explicit buffers, including zero,
take precedence. An upgrade to a version with any yanked file is skipped
unless the current version itself has a yanked file. The separate
`releases pypi` inventory and existing label-only inputs retain their
availability semantics: one non-yanked file is enough to be listed.
The local comparison checks ready updates, exact edits and re-planning,
not upstream's presentation of pending checks.

```sh
python3 -B scripts/pypi_project_native.py --binary "$RENOVO" \
  --reference-root "$REFERENCE" --legacy-binary "$PREVIOUS_RENOVO"
```

## Native verification

[Independent ordinary CLI comparison](ordinary-reference-evidence/independent-d02e6d3e-pypi-project.json)
SHA-256 `6b8f1951db45a758954b9a7437337235ef6b5b4535b1cd4ece8c4865128dd792`.

Both the full fixture bodies and the compact schema projections gave
the same plan, exact file bytes and fresh plan for all 15 manifests.
Each form took 42 commands: 12 plans with a patch and a fresh
plan, plus three no-change decisions checked a second time on the same
file. The pinned worker left 0.1.7 pending in three age cases. The local
test checked that no further update was ready, not the text of a pending
message.

The previous release and candidate agreed on 45 label-only
command pairs and three inventory pairs.
Across the three managers the age profile selected 0.1.5 rather than
label-only 0.1.6. The synthetic mixed-latest profile stayed at 0.1.5
rather than moving to label-only 0.1.7. The distinction is
intentional: listing files and selecting upgrades are different
operations. Existing supplied GitHub, Node, setup-action and asdf inputs
gave the same output in 192 more pairs. The worked example above
also matched its recorded plan, patch and replan. Total: 567 CLI
invocations, counting both binaries. These are correctness checks,
not timing data.

* Candidate `d02e6d3e4d20e073618694b1d4aec2474a219ae7c4b153fc79e1e97f00fd8b00`, source tree `191a35b2f54cb50fce1ac962456f269bba5670f1df5225ae1b01a3898dd1b2f1`, debug CLI
  `f5d4224c8e4083cbbeb4f14302fd48d4514ca67402109aef9bef1906da8a8730`. Its gzip archive had SHA-256 `51cbf83ce329217eff423e1cd12f98fb2471ce38b26e6da9f36004ed07c974ca`.
* Baseline `e0ee4388dc712c0da2fe5998e4218c538fa6899f34ac782881e67bc4c9bdee65`, optimized CLI
  `674cc19f77d7a6c608ec4fd96d5d04b92310a8ff528f1879a84eacfa0b43b041`, gzip archive `1cb7251744afc68a81a778fe8453c1be30017ef87badf4820ab63f8405c5beb9`.
* Both executables were compared byte for byte with the archived copy
  and checked by SHA-256. The new archive was checked again after
  reclaiming the private build target. Verification interval:
  2027-01-01T06:14:21Z to 2027-01-01T06:20:51Z.

Stable Rust 1.101.0 with mold, one build job, no incremental compilation
or debug symbols. Formatting, 51 tests in nine selected suites
(no skips), and strict all-target Clippy passed.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test pypi_project --test planner_current_age --test planner_python_types \
  --test planner_manager_age --test provider_matrix --test asdf_mixed_releases \
  --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```
