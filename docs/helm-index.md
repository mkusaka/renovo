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

Native verification is pending.
