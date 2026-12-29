# Offline plan comparison

Run `python3 scripts/compare.py snapshot.json capture.json --binary target/release/renovo`.
The harness executes only the selected Renovo binary with `plan` and supplies the
snapshot on stdin. It needs a separately captured and normalized reference.
Do not generate the reference from Renovo. No full-plan upstream capture is bundled yet.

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

## Live SemVer comparison

With Python 3.12+, Node.js 24 and a built Renovo binary, run

```sh
python3 -B scripts/semver_oracle.py --binary target/debug/renovo > capture.json
diff -u fixtures/oracle/semver.json capture.json
```

The first command fetches the pinned Renovate source archive and four npm
tarballs. It verifies the source SHA-256 and revision directory, then checks
each dependency's SHA-512 against Renovate's own lockfile. It extracts only
the needed source files, runs no install scripts, and invokes the unmodified
TypeScript module with Node's permission model and optional RE2 disabled.
Run on an isolated runner without secrets. For offline replay supply
`--archives DIR` with `renovate.tgz` from the pinned codeload URL and
`is-8.1.0.tgz`, `semver-7.8.6.tgz`, `semver-stable-3.0.0.tgz`, and
`semver-6.3.2.tgz` from the npm registry. The same integrity checks apply.

[The recorded run](../fixtures/oracle/semver.json) matched six of six synthetic
cases. The reference calls Renovate's SemVer provider to select the greatest
version satisfying `*`, require a strict increase, and compute the new value.
Renovo plans an exact npm dependency with major/minor separation disabled.
Only the next version (or no update) is compared. This does not exercise
Renovate's npm manager, grouping, config resolution, or complete CLI. The
output is independent of the full-plan capture format above. Exit codes are
0 for agreement, 1 for divergence and 2 for a failed probe.

When advancing the inventory pin, review the source digest, module imports
and locked dependencies before refreshing the capture. Investigate mismatches
before replacing the recorded run.
