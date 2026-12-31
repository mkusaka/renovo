# Fixed uv local leaf lock schema observation

Read-only preparation for a strictly bounded uv leaf lock inspector. It
does not implement a uv solver, new branch, registry access, package install
or a general lock authority.

## Fixed source

The prepared Renovate reference's
`lib/modules/manager/pep621/processors/uv.ts` searches for a sibling or
ancestor uv.lock. It handles configured index/source authority, including
multiple marker-disambiguated entries, and only emits transitive
vulnerability-related dependencies when appropriate. Lock maintenance
delegates to `uv lock --upgrade`; ordinary updates delegate to
`uv lock --upgrade-package`. A single lock-only/transitive identity may be
pinned to the approved target; multiple locked versions are not:
the runtime pin would apply to all resolution markers. The source's
`schema.ts::UvLockfile` picks the lowest version across multiple rows and
records their multiplicity and registry; virtual or editable workspace
sources identify declarations, not arbitrary remote packages.
`update-locked.ts` only reports already-updated for a single locked
identity exactly at the selected version.

The existing native ordinary `pyproject.toml` and sibling/ancestor
`uv.lock` guard protects unsupported artifacts, including hidden committed
locks, direct custom lock edits and generic stage/restore. Retain it.
The earlier
[`uv_lock_boundary_oracle.py`](../scripts/uv_lock_boundary_oracle.py)
observed a real stale lock and exact re-lock, not an inspector, registry
hash check or portable artifact proposal.

## Actual exact local capture

Actual host uv 0.13.15 (x86_64 Linux, executable SHA-256
`47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4`)
and Python 3.12.16, using the preceding inert fixture's six checked
metadata-only wheels. Only exact per-wheel dist-info METADATA/WHEEL/RECORD
with no package/source code is available. Archive SHA-256, size and names
were independently checked. The tool ran in an isolated user/network
namespace with `lock --offline --no-index --find-links ../mirror --no-build
--no-managed-python --no-python-downloads --no-cache` and explicit private
Python/home/cache; no install, build, source import or registry. Two
independent scratch directories produced **byte-identical raw manifest/
lock captures**, each with two locked repetitions and one stale-lock
rejection preserving the old bytes. Using an absolute find-links argument
instead caused uv to record a synthetic absolute scratch path and was held
by the comparator's no-absolute-path boundary. No normalization or editing
was applied to the successful relative captures.

```sh
python3 -B scripts/uv_leaf_schema_reference.py --uv FIXED_UV \
  --python FIXED_PYTHON_3_12 --check-capture
```

The exact synthetic capture
[`tests/support/uv_leaf_lock.json`](../tests/support/uv_leaf_lock.json)
has SHA-256 `50db5a3df768dc7a155ad5569549626eb8c7f4f26f72d0eaebd4438608ab8967`.
Static Python 3.12 and 3.13 checks passed three tests each. Each capture
has these actual shape properties:

- uv lock format version 1, revision 5, requires-python `==3.12.*`,
  corresponding to the fixture's PEP621 `>=3.12,<3.13`.
- Exactly two packages, a virtual root source `.` with one dependency
  name and exact requires-dist metadata; a selected direct leaf whose
  source registry is the external relative find-links mirror `../mirror`.
- Three exact ordered wheel filenames (pure-Python, Linux platform,
  Windows platform), and **no wheel lock hash or size fields**. Each
  independent supplied wheel receipt records a SHA-256 and size, but
  that is not an uv.lock hash binding or proof of current mirror contents.
- Root package identity/version, Python range and wheel tag identities
  remain fixed across the admitted 1.0.0 → 1.1.0 fixture update.

## Strict leaf inspection design (source only)

A separate read-only inspector may verify only this exact virtual root,
one direct canonical normalized stable literal pin, lock format/revision,
Python-range normalization, complete ordered root record and requires-dist
identity, exact leaf source and wheel filenames/tag roster, independently
supplied receipt identities, and input digests. Reject missing/duplicate
packages, extra entries or dependency edges, marker/optional/workspace/
editable/path/URL/git mixtures, noncanonical normalized names and
unreviewed metadata. Distinguish a registry/path *claim* in a lock from
actual wheel bytes independently supplied by the fixture. The captured
external local mirror is not a self-contained committed project or
hash-bound public registry; neither portable/remote stage nor full solver
acceptance follows from this read-only inspection or the actual offline
witness. A stricter public registry hash-bound format or a reviewed local
mirror ownership mode would be a separate artifact receipt gate.

### Native strict read-only candidate

The `inspect-uv-leaf-lock` command consumes a schema-1 JSON
object containing the exact manifest and uv.lock text plus a complete
`trusted` array with each wheel's `filename`, `sha256`, `size` and
`data_base64` bytes (up to 32 bounded complete wheel receipts). It has
no filesystem or subprocess path. It independently checks:

- Exactly `[project]` with canonical root name/stable version, known
  Python range and one canonical stable literal dependency declaration;
  only the known `[tool.uv] package = false` virtual project control.
- Exactly lock format version 1/revision 5 and known normalized Python
  range, ordered unique two-package root/leaf identities, exact root
  dependency and requires-dist metadata, literal external source
  `../mirror`, complete and unique ordered wheel filename/tag roster.
  No extra graph, markers, optional/workspace/build/alternate source
  configuration, unreviewed fields, registry URLs or wheel hash fields
  in this local shape.
- Complete one-to-one supplied wheel receipt identities, independently
  recalculated SHA-256/size and ZIP magic for the supplied compressed
  bytes, without inflating or executing artifacts. This does **not**
  authenticate the archive contents' metadata or any current mirror file.
  The fixed independent runtime fixture checked actual inert archive
  metadata separately.

Success reports `consistent: true`, `supplied_receipts_sha256_verified`
(count), exact ordered lock wheel names, and `lock_hash_bound: false`,
`portable: false`, `source_verified: false`, `artifact_verified: false`.
Ordinary guard behavior is unchanged; no candidate mutation, remote
registry grant, mirror or release provenance follows from this observation.
The reference script's optional `--binary` verifies the native inspector
against both exact raw real uv captures, and holds stale manifest, missing
receipt and alternate source. The bounded native verification is recorded separately below.

### Native exact verification result

The combined source `5fdefcd93d7995bd2e6e2d934287fb200f1f3f0db4c11c4c1b310892bb669fdd`
passed official Rust 1.101.0 Nextest **625/625** (16 existing skips,
six binaries including library, Helm/uv/ownership/lookup/workspace) and
Clippy with warnings denied, formatting and diff checks. The new
dependency-info and CLI contained both new modules/commands; immutable
executable SHA-256
`5a142efe01aeb91f274d5ee488b2be15f8c9a1ccd452a089afd9a26293252319`.

The independent exact fixed local uv replay with `--check-capture
--binary RENOVO` passed both actual old/new native reports, including all
three supplied archive SHA-256/size identities per version and exact
ordered lock filenames. Native stale manifest, missing receipt and
alternate source probes all held. Actual uv locked repetitions 2/2 and
stale rejection 1/1 passed with unchanged old bytes. Python 3.12 and
3.13 passed all 3/3 uv capture/receipt static tests each. The lock's wheel
hash omission, external mirror path and the distinction between supplied
receipt digest and actual source verification remain explicit; no solver
or local/remote branch authority follows from the read-only report.


The fixed official x86_64 uv wheel already used by the reference wrapper
was independently fetched at its exact published length 18,220,893 and
SHA-256 `58264a947daa2a6da71cd7d63542c0cb3369e70aec905fa13d936d7c67c93b28`.
Read-only ZIP member inspection of the unique
`uv-0.13.15.data/scripts/uv` (39,869,752 bytes) gives the exact same
executable SHA-256 `47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4`
as the actual host uv used above. No fetched-wheel installation or
lifecycle execution was needed for that verification. The existing fixed
wheel reference gate therefore explicitly checks that executable hash.
