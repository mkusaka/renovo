# Helm index metadata for an unlocked chart

## Fixed source comparison

Status: the fixed upstream behavior is recorded below.

The existing [Helm inventory](../scripts/helm_oracle.py) compares labels.
[This comparison](../scripts/helm_index_source.py) instead asks Renovate
to extract one exact dependency from a root `Chart.yaml` with
`apiVersion: v2`, look up the chart through the `helmv3` manager, apply
one ready literal change, and scan again. The original root chart version
is separate from the quoted dependency version. The file, fixed clock
and package rules are controls, not observed user projects.

The only repository input is the same historical `index.yaml` bound by
the inventory: 60,381 bytes, SHA-256
`170219d3ad0bb12e7b7a4a95a00184cfab9b825dbc03f5fe53aa2676727995d4`.
The probe intercepts the text read, not the YAML parser or Helm schema.
It supplies the entire page to the pinned source. The 12 cases cover
the three fully dated charts: acs-engine-autoscaler (12 versions),
aerospike (11) and airflow (39). The remaining 27 ambassador versions
stay on the page but are not selected: 1.0.0 lacks a publication time.

Checks bind package, explicit repository, complete version order, dates
and digests to the historical page. Raw `deprecated` is distinct from
a normalized release flag. A per-package bound, a two-day delay, and
a one-day delay just below and just above the 30-minute buffer boundary
exercise ordinary policy. The same one-day delay is also tried with an
explicit zero buffer. Source edits must leave all other bytes untouched;
a second lookup distinguishes pending checks from another ready edit.

Run with the pinned source checkout and Node executable. Use a fresh
output path; `--verify` instead of `--output` compares exact bytes.

```sh
python3 -B scripts/helm_index_source.py --reference-root "$REF" \
  --node "$NODE" --output "$OUT/helm-index.reference.json"
```

No live repository request, URL traversal, chart download, digest pin,
Helm tool invocation, project code, lock file, artifact worker, public
planner, staging or publishing is part of this comparison.

## Measured source behavior

[Captured source rows](../fixtures/helm-index.reference.json), SHA-256
`c705e626c31cc274a88f0b4d74ef427e54cd13ccd7838c7d83996f46044082da`, use
Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114` and Node 24.22.3.
The 2027-01-01 19:11:02–19:11:12 UTC run made 24 in-memory index
reads and 24 manager lookups. The normalized release lists match all
62 selected versions in archive order, including dates truncated to
milliseconds, and preserve the supplied digests as metadata.

| Chart | Initial results | Fresh lookup |
|---|---|---|
| acs-engine-autoscaler | 2.2.2 unchanged; 2.2.1 and 1.0.0 advance to 2.2.2; the `<2.2.2` rule takes 2.2.0 to 2.2.1 | No ready or pending update |
| aerospike | 0.2.8 unchanged; 0.2.7 and 0.1.7 advance to 0.2.8; with two days, 0.2.6 takes 0.2.7 | Only the delayed case has 0.2.8 pending |
| airflow | 2.8.5 waits for 2.8.6 at UTC second 1559553996, advances one second later or with zero buffer; 2.8.4 takes 2.8.5 at the earlier instant | 2.8.6 still pending in the two earlier buffered cases |

Nine literal edits, two already current and one pending-only input.
Two edits passed over a newer pending version. There are zero further
ready updates, not zero outstanding releases: three remain pending after
the fresh scan. The raw `deprecated: true` on 2.2.2 did not translate to
a deprecation flag in the Helm schema. The 2.8.6 release timestamp
`2019-06-02T08:56:36.118Z` explains why one whole second changes the
outcome at the 88,200-second threshold.

The first run (19:09:08–19:09:16 UTC) stopped in the Python comparison,
after all source observations, because it assumed digest metadata would
be absent. The original lookup actually retains each candidate's
`newDigest`: all 13 first and fresh candidates match the selected version's
index value, none is lock-only, and no digest is written to the manifest.
Only that Python assertion changed. The unchanged Node probe and inputs
produced identical observations in both runs (compact, sorted-key JSON
SHA-256 `8276a4f3430aba90144c52467a825c371b00d38fde12ffb71c0f40946ea0af3c`).
That does not establish digest pinning, integrity of an archive, or any
artifact update.

Recheck the source receipt without replacing the fixture:

```sh
python3 -B scripts/helm_index_source.py --reference-root "$REF" \
  --node "$NODE" --verify fixtures/helm-index.reference.json
```

## Offline snapshot input

For the ordinary `plan` and `patch` commands, supply a single
`helm_index` object alongside `files`, `config`, empty `releases`
and `time.now` (UTC seconds). The object contains:

- `observed_at`: the snapshot observation second, no later than the clock.
- `query`: the exact `packageName`, `registryUrl` from the declaration and
  `url` of that registry's `index.yaml`.
- `body`: the full v1 repository index as a string. The parser retains
  the existing inventory limits and selects dates only for this chart.

Use the simple single-owner root layout from the source fixture: an
unlocked v2 `Chart.yaml`, stable root version, and a double-quoted
dependency version with explicit `https://charts.helm.sh/stable` repository.
No competing release catalogs or supplied publication times. All selected
versions must be canonical stable triplets with complete fractional UTC
creation times. Use the ordinary implicit selector as in the supplied
configurations, not the separate explicit literal mode or a range strategy.
An omitted age buffer uses 30 minutes; explicit zero stays zero. Only the
dependency version is edited. No extra lookup, manifest digest or chart
archive is produced. Ready updates and exact edits are the comparison
surface, not source pending or digest metadata reporting.

The [full-page comparison](../scripts/helm_index_native.py) reads the
pinned index from the reference checkout, not from a network endpoint.
The [Rust tests](../tests/helm_observed.rs) separately construct small in-memory
catalogs from the observed version/date rows. These are not full-page runs.

```sh
python3 -B scripts/helm_index_native.py --reference-root "$REF" \
  --binary "$BINARY" --legacy-binary "$PREVIOUS"
```

## Observed native results

[Independent CLI record](ordinary-reference-evidence/independent-6f78755f-helm-index.json)
SHA-256 `2f3aa9861e58cff2db988da3216a45aaa6ba5541c8214564263444d246bb3d46`.

The complete historical page matched all 12 ordinary source decisions.
There were 33 commands: a plan and a fresh plan for each input, plus
nine edits. Each edited file matched the source bytes. No fresh plan
selected a ready update. On `airflow-older`, the independent repeat
changed only `2.8.4` to `2.8.5`. The root version stayed at `0.8.0`.
The three fresh pending observations belong to the source; this
comparison does not assert pending or digest reporting in the CLI.

Supplied metadata and labels gave different choices in 2 of the
twelve cases. This compares input modes, not binary revisions. The
legacy input does not carry the implicit 30-minute buffer. At second
`1559553996` it selected `2.8.6` in both `airflow-before` and
`airflow-older`. With supplied metadata the former had no ready
change and the latter selected `2.8.5`. On identical legacy inputs
the old and new CLIs matched on 34 stdout pairs and
eight inventory pairs across all four charts. Seventeen prior
control profiles matched on 1,523 additional pairs: 983 for the eight
npm profiles, 396 for GitHub releases, Node, setup actions, asdf and
PyPI, 93 for Cargo sparse, and 51 for HTML. The 3,167 CLI invocations
include an additional previous HTML inventory command and the three
commands for the repeated airflow example. This measures output
equivalence, not speed or live registry behavior.

* Candidate `6f78755fef0d90d7259ef33dde0d28e997aebb18d1bd09d06d9a849fd46403f3`,
  source tree `837c3f86728bdebebd886b99166c35838ccef53e46498cb9c45b8b5a927fb9e4`,
  debug CLI SHA-256 `8e095ba21e1e2d403c1cda93ffe027db5209eb757f7483ec9df1de9460692327`,
  gzip SHA-256 `0cd91196d94289ce0283ccdfca9c4d398f085096483ba1ae4bebc55beba983e5`.
* Baseline `5313b8c4a8a0484f5cc5b137d116a9dad50d42ae605061827f3a412af1bfe068`,
  source tree `1f0b58803b637d4a701991077cb00f83704afe8ff22452d24f37cff12453cc1e`,
  release CLI SHA-256 `06d6df0f5eefea71043c76c58a741a7484aebd2c6ae6480750c8947c29c84ad2`,
  gzip SHA-256 `762f0d28cc2a0e29d7202bd86e34f9d276b0c9b79e39002346a454d57433925b`.
* Both archives were restored and compared byte for byte. The
  candidate was rechecked after compiler cleanup. The native gate
  ran from 2027-01-01T19:42:11Z to 2027-01-01T19:53:47Z.

Stable Rust 1.101.0, mold, one build job, no debug symbols or
incremental compilation. Formatting, 109 selected tests in 19 suites
(none skipped) and strict all-target Clippy passed.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features --test helm_observed --test helm_index --test npm_alias --test planner_alias_ignore \
  --test html_cdnjs --test registry_matrix --test crate_sparse \
  --test cargo_requirements --test planner_cargo_types \
  --test npm_packument --test pypi_project --test planner_current_age --test planner_python_types \
  --test planner_manager_age --test provider_matrix --test asdf_mixed_releases \
  --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```
