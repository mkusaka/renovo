# Offline plan comparison

Run `python3 scripts/compare.py snapshot.json capture.json --binary target/release/renovo`.
The harness executes only the selected Renovo binary with `plan` and supplies the
snapshot on stdin. It needs a separately captured and normalized reference.
Do not generate the reference from Renovo. No upstream capture is bundled yet.

Capture Renovate at the [inventory revision](upstream.md) with the same files,
resolved configuration, registry responses and time. Store the following JSON fields:

- `schema` is the integer 1. `revision` is the full pinned commit SHA.
- `snapshot_sha256` is the lowercase SHA-256 hex digest of the exact input bytes.
- `groups` is an array of objects with a string `name` and nonempty `updates`.
  Each update has string `next` and object `dep` with string fields `manager`,
  `datasource`, `name`, `current`, and `file`. Preserve version prefixes.
- `warnings` is an array of normalized diagnostic strings. Do not drop warnings.

Comparison ignores order and job partitions but preserves duplicate counts.
A modified group counts as one missing and one unexpected group. The script reports
counts only. It checks provenance labels, not capture authenticity. It does not
compare patches, PR state, or isolation. Exit 0 means a match, 1 means a difference,
and 2 means invalid input or execution failure.

Run `python3 -m unittest discover -s scripts -p 'test_compare.py'` for synthetic
harness tests, which are not evidence of Renovate parity.
