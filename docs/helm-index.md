# Helm index metadata for an unlocked chart

## Fixed source comparison

Status: prepared, not measured. No native selection result yet.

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
