# Pinned literal npm replacement inspection

The `config:best-practices` bundle includes `replacements:all`.
The pinned npm literal replacement slice contains 136 ordered rules,
135 with canonical npm source names, and two that omit an explicit
replacement version. The inventory from the complete best-practices
bundle is identical to the replacements bundle at the pinned revision.
The historical `react-query/devtools` selector is not an ordinary
canonical npm package declaration and remains unmatchable in this scope.
No dynamic replacement template appears in this npm replacement slice.

`renovo inspect-best-practices-replacements` accepts a profile consisting
of exact raw repository JSON5 and root package.json source bytes with
lowercase SHA-256 digests, a base SHA and separately reviewed current
version observations of selected direct dependencies. It accepts an exact
normalized policy catalog, verified against the revision-pinned digest:

`fb3828838bd89e61fa3e318bda8322a0fbe60e3fa2622529488987640ea1eee8`

The comparison driver can produce that factual catalog from a prepared
and verified local upstream reference checkout, with no network access
or dependency on the upstream runtime in native inspection:

```sh
python3 -B scripts/public_replacements_oracle.py RENOVATE_ROOT --catalog-only > npm-replacements.json
```

The request has `schema: 1`, `base`, `profile: {base, config,
config_sha256, manifest, manifest_sha256}`, `catalog` (the exact
catalog JSON text, not a pathname), and `observed: {base, declarations}`.
Each declaration includes `dep_type`, `dep_name` (local alias/name),
`package_name` (registry name), `current` (exact declared string) and
`current_version` (separate reviewed actual version). Scoped versions
must be stable and satisfy the exact or caret/tilde declaration.
Unknown or duplicate declarations, input source/digest drift, unrelated
versioning, noncanonical package names and unsupported raw config
effects are rejected. The trusted caller remains responsible for actual
source/lock identity, provenance and current-version evidence.

The finite replacement rules preserve pinned order. An exact
`matchCurrentVersion` selector is tested against the declared range
(as in the pinned upstream matcher), while other version constraints
use the observed stable version. A match reports the literal target
name, optional version and matching rule indices, with
`ordinary_held: true`. A missing replacement version is a separate
hold; the preview does not invent a target version. An unmatched
declaration means only that the finite pinned replacement policy does
not apply, not that all other planner policies allow an update.

The output explicitly states `full_config_supported: false` and
`executable: false`. This inspection does not select a release, add
or rename a dependency, edit a lock, dispatch a worker or authorize
publication. These operations require their own independently verified
compatibility and authorization gates.

The fixed source comparison exercises the two original public JSON5
configs and 19 stable actual root declarations with synthetic
lower-bound current observations, plus 2,405 synthetic alias declarations
covering boundaries for all 135 canonical replacement rules. It tests
stable adjacent versions, exact selectors against declarations with
different observed versions, ordered repeated packages, explicit
versions and version-less holds. The comparison replays both raw and
canonically migrated source in native inspection. Public lower-bound
observations are not claims about installed production versions.

The replay also contains explicit stale base/digest, changed catalog
bytes, duplicate declaration, missing/out-of-range current version
and mismatched/invalid identity requests. They must fail without
emitting a partial decision or echoing the supplied values.

Verification on combined C6/C7 tree
`4b9ed1b32fefdf152728fdfcb1e19991114d6e713990ebdcbec743407390dbc1`:
Ohm targeted Nextest 540 tests passed (13 environment-dependent
skips); target Clippy with warnings denied passed. The fixed upstream
and native raw/canonical replay compared 4,848 decisions, covered
all 135 canonical catalog rules across 2,405 synthetic and 19 actual
public declarations, and reported zero unexpected differences. The
2,304 ordinary-update conflict holds include 36 version-less holds;
all 11 explicit tamper requests were rejected. The one noncanonical
historical selector remains outside canonical scope. This commit
preserves the exact tested C7 production code.
