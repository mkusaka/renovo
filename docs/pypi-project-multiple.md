# Two ordinary PyPI pins in the same Python manifest

A release with a yanked file, or one that has just landed, can delay
one dependency while another is ready. The useful question is which
lines change, what is left untouched and whether the next scan finds
any more ready changes. The [single-pin comparison](pypi-project.md)
cannot establish those properties for shared manifests.

The [source driver](../scripts/pypi_project_source.py) has an optional
`--multiple` mode. It runs the pinned extractors on the entire file. In
the order of the extracted dependencies it runs the real lookup against
the two archived project responses, invokes `doAutoReplace` for each
ready update using the extracted index and compares the written file
with the buffer after each edit. A fresh extraction and lookup covers
**both** dependencies even when one or neither changed.

These are the inputs, not an assertion about upstream branch grouping:

| Profile | First declaration | Second declaration | Minimum age |
| --- | --- | --- | --- |
| Age | numpy 1.5.0 | azure-cli-monitor 0.1.4 | 3 days |
| Reverse, no final newline | azure-cli-monitor 0.1.4 | numpy 1.5.0 | 3 days |
| Latest mixed | azure-cli-monitor 0.1.5 | numpy 1.5.0 | unset |
| Current mixed | numpy 1.5.0 | azure-cli-monitor 0.1.6 | unset |
| No-ready control | numpy 1.5.1 | azure-cli-monitor 0.1.5 | 3 days |

Each profile is expressed as exact `==` pins in `requirements.txt`,
`[project].dependencies` and `[packages]`. All use the same group name
and `separateMajorMinor: false`, with the clock fixed at 2018-05-23
00:00 UTC. As in the single-pin input, azure-cli-monitor 0.1.6 has a
yanked file in the archived fixture. Both mixed controls also mark the
first file of 0.1.7 as yanked synthetically.

Initial lookups consume the full archived bodies and fresh ones the
compact projection after comparing both with the upstream schema.
The multi-pin receipt references the single-pin fixture by SHA-256
only after every project projection and raw datasource result matches.
It records the current, ready and pending results from each new lookup.
No network, package installation, project code, solver, lock operation,
Git write, branch or publication is involved.

## Pinned source observations

Source commit `05b027e09368a37dad105e50342fbcee3368e6ff0d7f0c655fe9fbe2ffb1ff98`,
Node 24.22.3, upstream `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.

* 2027-01-01T06:39:32Z to 2027-01-01T06:39:40Z: the original 15 files
  produced the same [single-pin bytes](../fixtures/pypi-project.reference.json)
  across 30 in-memory adapter requests, SHA-256
  `fb3e006f171ed55610cad74336598ae17e054159871a431d8cffc5054905ea1f`.
* 2027-01-01T06:39:40Z to 2027-01-01T06:39:48Z: 15 [two-pin files](../fixtures/pypi-project-multiple.reference.json),
  60 adapter requests, 12 changed files and 21 literal edits. SHA-256
  `f55d2253410627029e8933b1b00c39f4742750ce1f1047db0d826d6e5398ad07`.

Both pins changed in nine files. Reversing the lines reversed the
observed edit order without adding a final newline. In the three latest
mixed cases the first pin (azure-cli-monitor 0.1.5) stayed put while
NumPy advanced from 1.5.0 to 1.5.1. In the three current mixed cases
azure-cli-monitor advanced from the already deprecated 0.1.6 to 0.1.7.
The no-ready controls had no edited bytes.

The fresh scans included 9 pending updates. No ready update remained.
This records the source lookups and edits, not the display of a pending
check on a particular platform.

```sh
python3 -B scripts/pypi_project_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/pypi-project.reference.json
python3 -B scripts/pypi_project_source.py --multiple \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/pypi-project-multiple.reference.json
```

## Ordinary local plan and patch

Use the same [project JSON input](pypi-project.md#ordinary-offline-input)
as for one pin. For two pins provide both project bodies under their own
`pypi:<name>` keys, each with its own query and observation time. For
example, replay the reversed, multiline project dependencies:

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from pypi_project_native import MULTIPLE, pair_request
from pypi_project_source import single_receipt
single = single_receipt()
cases = json.loads(MULTIPLE.read_bytes())["cases"]
case = next(c for c in cases if c["label"] == "reverse:pep621")
print(json.dumps(pair_request(single, case, bodies=single["projects"])))
PY
```

This path covers one ordinary manifest, one Python manager and one or
two distinct direct declarations, with the whole manifest accounted
for. The manager's default age buffer is applied only after matching the
physical entries, extracted dependencies and supplied projects. Each
current version controls its own eligibility for deprecated updates.
The ordinary package rules can still independently keep a sibling fixed.

The comparison checks the ready set by package, not an incidental order
of updates in a CLI job. For each two-edit result it also starts from the
source's first intermediate buffer, requires only the remaining sibling
and compares that second patch with the final file.

```sh
python3 -B scripts/pypi_project_native.py --include-multiple \
  --reference-root "$REFERENCE" --binary "$RENOVO" \
  --legacy-binary "$PREVIOUS_RENOVO"
```

## Native verification

[Independent ordinary CLI results](ordinary-reference-evidence/independent-e25ea06d-pypi-project-multiple.json)
SHA-256 `73aca201cffae70aa7858388b3147eb8fe33c6ec52f019453f9d12a94c09df18`.

Both full and compact inputs matched the original source on all 15
two-pin files: nine with two edits, three with only the second pin
changed and three unchanged. The cases with two edits also matched
after starting from the first source edit. The fresh plans had no
ready changes. The nine pending source observations are retained as
data, not a check of pending status presentation.

Each form used 60 ordinary commands: 15 initial plans, 12 grouped
patches, 15 fresh scans and nine intermediate plan/patch pairs.
The previous and new binaries agreed on 45 two-pin label-only
command pairs. 12 of the 15 files had different version decisions
between supplied metadata and labels alone. For example, in the age
cases the labels include azure-cli-monitor 0.1.6. With its yanked file
observed, the latest ready update from the clean 0.1.4 is 0.1.5.
NumPy still advances to 1.5.1 in both modes.

Single-pin regression: 15 files, 42 commands for each form on each
binary, plus 45 label-only pairs and three inventory pairs. Earlier
GitHub release, Node, setup-action and asdf inputs matched in 192
pairs. The two worked examples were each replayed through plan,
patch and fresh plan. Across those checks: 864 CLI invocations.
These are functional observations, not performance measurements.

* Candidate `e25ea06dcc240dd9898f44334a4f092e7c3649684bf9ae8cfd9ae7af5784219b`
  (source tree `651ace744f3c64a0c1037929ba34f010a285020c9627f0c885c554583f4f20bd`),
  debug CLI SHA-256 `916ef3cfe9c423e3e7b8736b1a709b96921b976e84928bb9622e951c9e79f321`,
  gzip archive `fc14eac7e5a29e17ebbdd8e07d9d312c36827693af651c0201fdea3c761c6c08`.
* Baseline `3f670f8d73aafe264d0f9e0a8d767d5ed5389e9ab1698ecc8d21b50ef6973c7c`
  (source tree `25c1b19765f00bfcf813a6cada05b71437bd2b3a95cd74cb332f33ea71fcabf0`),
  optimized CLI SHA-256 `b987417367db5eb41c5551247f273ea670d67b4f41590df9e99ccb062bafb97d`,
  gzip archive `48ed0dd6d7a09f7aa1ae2cdf510a23d70e8a1d8389c5679b6f6b7493dff76e6e`.
* Both executables matched the restored bytes and SHA-256. The
  retained candidate archive was checked again after reclaiming
  compiler output. Native gate 2027-01-01T07:20:54Z to 2027-01-01T07:27:54Z.

Stable Rust 1.101.0, mold, one build job, incremental compilation
and debug symbols disabled. Formatting, 53 tests in nine selected
suites (none skipped), and strict all-target Clippy passed. The
additional package-rule test is native-only, not another source case.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test pypi_project --test planner_current_age --test planner_python_types \
  --test planner_manager_age --test provider_matrix --test asdf_mixed_releases \
  --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```
