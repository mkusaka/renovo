# Ordinary npm packument observations

This comparison uses two pinned historical response bodies, not a live
registry or a package installation. A packument is the per-package JSON
with all known releases, dates and tags. Selection is not equivalent to
taking the largest version in a list.

* `q`: 74 archived versions. The `latest` tag is 1.4.1 whereas `future`
  points to 2.0.3; one release is a prerelease.
* `coffeelint`: 72 archived versions, including a deprecation notice for
  1.15.1 and millisecond publication times up to 1.16.0.

The manifest, clock and public HTTP cache-control header are synthetic.
The comparison replaces only the npm HTTP JSON read. It checks the
package URL and invokes the original response schema and datasource,
`extractPackageJson`, `lookupUpdates` and `updateDependency` in memory.
The original module reads the archive-derived object, not a list of
preselected candidates. No workflow, endpoint, installer, solver,
repository code, lock worker or branch operation runs.

Nine ordinary package.json files contain 11 exact pins. The cases cover
below, at and above the latest tag; a clean and an already deprecated
current; two files combining dependencies and devDependencies; and an
age threshold on either side of the fractional-second timestamp.
Each initial and fresh lookup is repeated with a projection retaining
the name, versions, deprecation notices, upload times and tags. The
comparison checks those selection fields and the edits, not equality of
repository, engine or tarball metadata omitted from the projection.

The source fixture must record every HTTP substitute request, the
observed filter options, lookup decisions, each intermediate and final
buffer, and the fresh lookup with no ready update. The group name is a
policy input; no source branch generation or pending-status presentation
is inferred from those lookups.

## Source verification

Reference `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3.
[Observed decisions](../fixtures/npm-packument.reference.json)
SHA-256 `3ad8895cf10b966b2979bcc30c0d5bc4266b99b5e6a0f83934d90fabe39b0df7`.
Source-only driver commit `39a5853f37fddcea0a50dbcff129e5508ae7f608eafc3330ad64618c07450203`.
Capture 2027-01-01T07:37:38Z to 2027-01-01T07:37:51Z, 44 in-memory requests. Both forms
agreed: 7 files changed with 8 edits in one pass, then 3
pending updates and no ready changes on the fresh scans.

With the observed defaults (`respectLatest`, `ignoreDeprecated`,
`ignoreUnstable`, maximum major increment 500 and a 30 minute age
buffer):

* `q` 1.4.0 moved to 1.4.1; 1.4.1 did not move. Starting at 2.0.0,
  already above the latest tag, selected 2.0.3.
* With a minimum age of 442 days, `coffeelint` 1.14.2 moved to 1.15.0.
  1.15.1 was old enough but deprecated; versions 1.15.2, 1.15.7 and
  1.16.0 were too recent. Without an age minimum, starting from the
  deprecated 1.15.1 moved to 1.16.0. The combined age case changed
  both declarations to `q` 1.4.1 and `coffeelint` 1.15.0. The other
  combined file changed only its devDependency and kept its missing
  final newline.
* At 2017-07-06T00:00:00Z, 1.16.0 was 23,846,617.827 seconds old,
  short of the effective threshold by 173 ms. One second later it was
  eligible. Rounding the publication down would admit it too early.

```sh
python3 -B scripts/npm_packument_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/npm-packument.reference.json
```

## Ordinary offline plan and patch

Use the optional `npm_packuments` map instead of an `npm:<name>` entry in
the flat `releases` list. For each exact declaration supply:

* `observed_at` in integer UTC seconds, no later than `time.now`;
* `query` with `packageName` and the full public package URL;
* `body` with the matching name, a stable `dist-tags.latest` and
  `versions` and `time` entries for every version. Each version record
  includes the name, version and any deprecation notice. Dates in this
  lane use ISO UTC with three fractional digits. Full archived bodies
  also work as input; selection ignores unrelated fields.

The command consumes supplied data; it does not contact a registry or
prove that the response is current. To print the ordinary plan input
for the two-pin age case and pipe it to the CLI:

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from npm_packument_native import reference, request
data = reference()
case = next(c for c in data["cases"] if c["label"] == "combined-age")
print(json.dumps(request(data, case, packages=data["packuments"])))
PY
```

Use the same JSON with `patch <group-name>` to get the changed file.
The produced file remains an offline proposal.

This scope is one root `package.json`, one or two distinct plain,
unscoped exact stable pins in `dependencies` or `devDependencies`
and optional name, private or version fields. Every pin must be present
in the supplied bodies, including an unchanged sibling. No other npm
manager input, lockfile, workspace, alias, range, registry override,
peer/engine handling, package-wide deprecated latest tag, source rule,
current-age rule or per-rule versioning is inferred. The normal public
and raw inventory interfaces retain their original contracts.

The ordinary planner reuses the source release filter for latest,
stability, deprecation and major advance. It inserts no default buffer
into other managers. An explicit npm or root buffer still applies.
Because the scheduler uses whole seconds, taking the ceiling of the
millisecond publication time before comparing whole-second thresholds
preserves the two sides of the observed age boundary.

```sh
python3 -B scripts/npm_packument_native.py \
  --reference-root "$REFERENCE" --binary "$RENOVO" \
  --legacy-binary "$PREVIOUS_RENOVO"
```

Native verification is pending.
