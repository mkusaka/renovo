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
## Separate fixed actual synthetic private HTTPS index witness

The local find-links lock above does **not** contain wheel hashes. A new
independent actual UV witness uses a PEP503 HTTPS simple index, bound to a
fresh private loopback-only user/network namespace with no external
routes. The bwrap mount/PID/user sandbox drops all capabilities and
checks no-new-privileges, distinct namespace identities, only loopback,
and that no host trust stores, external hostname configuration,
credentials or unrelated workspace are mounted. The fixed UV 0.13.15
binary SHA-256 remains
`47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4`.
CPython 3.12.16 in this witness had exact executable SHA-256
`ffa91f4fb142089dcfe1b2b874ce8641ef1a6f55c2505b8a81ca687ed7b8e796`;
only its interpreter and read-only standard library are mounted, with
a separate empty read-only site-packages overlay. The fixed Node
24.22.3 runner serves only the known inert fixture.

The synthetic HTTPS authority is
`https://wheels.example.invalid:18443/simple`. The first synthetic
certificate attempt was correctly rejected by Rustls's
`CaUsedAsEndEntity` policy. The successful witness creates a separate
short-lived synthetic root CA and CA:false signed SAN leaf, mounting
only root certificate, leaf certificate and leaf server key. The root
signing key remains outside the sandbox. No insecure-host exception
or host trust store is used. A fresh locked project without the
synthetic CA was rejected *before* any server HTTP request.

The fixed local index serves only exact index/wheel allowlist paths and
GET/HEAD/bounded single-range responses. It advertises SHA-256 fragments
for exactly six independently checked metadata-only wheels (three per
version); no source distributions or package code are available. Its
raw HTML SHA-256 is
`b136751a5b5e8e474b1e4dbfb3e435d9d03a20122cd9a29d7a78d979703f2dba`.
Actual UV `lock` updates 1.0.0 → 1.1.0 in a private synthetic project
using explicit single default index, fixed Python, no config/sources,
no build, no managed Python/downloads, no cache and synthetic root
trust. Two isolated runs each observed:

- Two actual updates and two locked byte-identical repeats.
- A stale locked operation rejected and preserved the old lock bytes
  (three **private** fixture HTTP requests before rejection, not zero).
- Both raw format-1/revision-5 locks contain two package records, exact
  ordered root metadata and the HTTPS registry source, plus three
  wheel records with `url` and `hash = "sha256:..."` only. All six lock
  hashes matched independently supplied exact fixture wheel bytes; **zero
  size fields** were emitted in these PEP503 locks.
- Nine private fixture HTTP requests, including three range requests.
  Actual UV requested only the Linux-tagged wheel for each of the two
  versions. Windows and universal-wheel hashes are lock/index metadata
  matched independently to supplied bytes, not claims those archives were
  fetched by the runtime. No package install/build/import, external
  registry request or credentialed worker.
- The existing native local-only inspector correctly held both actual
  HTTPS shapes. This is a separate source/format observation; it does not
  expand the existing local mirror authority, ordinary or reviewed
  artifact writing or remote publication.

The exact raw fixture capture is
[`tests/support/uv_https_leaf_lock.json`](../tests/support/uv_https_leaf_lock.json)
SHA-256 `336f012ee86b94d6ea7045d078a3a703fb1fe22c88c739ca3a34d35412379420`.
Reproduce the raw source/lock/index and receipt payload with the
fixed tools (Linux x86_64):

```sh
python3 -B scripts/uv_https_mirror_reference.py --uv FIXED_UV_0_13_15 \
  --node PINNED_NODE_24_22_3 --python FIXED_PYTHON_3_12_16 \
  --binary RENOVO --check-capture
```

The capture comparison checks exact raw manifest/lock/index/receipt
payloads and tool version/hash. Actual request counts and interpreter
executable hash are separately reported per run. The observation
supports a new *strict read-only* hash-bound before/after pair gate, not
a general UV solver, remote registry authorization, artifact metadata
authenticity or package execution.

### Separate strict HTTPS leaf pair review

A distinct read-only command `review-uv-https-leaf-lock-pair` consumes
one bounded named schema-1 object. It is deliberately not the existing
`inspect-uv-leaf-lock` local source mode:

- `authority` is one canonical literal HTTPS origin and exact /simple
  path, without query, fragments, credentials or aliases. The separate
  `index` receipt includes the exact package URL `AUTHORITY/PACKAGE/`,
  raw HTML and SHA-256. Only the exact observed PEP503 inert HTML subset
  with one canonical adjacent /packages wheel URL and SHA-256 fragment
  per stable literal release is admitted. Unknown, extra, duplicate,
  reordered or omitted index rows hold.
- `tool` identifies fixed UV 0.13.15 wheel archive, binary SHA-256 and
  Python 3.12.16. It is caller-supplied receipt identity, not proof of
  actual runtime invocation or interpreter authenticity.
- `original` and `candidate` contain raw manifest and uv.lock bytes,
  independently stated SHA-256 for each, and complete independent
  `trusted` wheel byte receipts (filename, SHA-256, size, base64 encoded
  compressed bytes). Each virtual-root, one-leaf schema v1/revision5
  lock's exact URL/hash-only ordered wheel roster must agree with the
  supplied index and each freshly recomputed archive digest. All
  distinct release receipt digests must be distinct; non-targeted record
  changes hold. This specific PEP503 shape contains **no wheel size in
  the lock**; receipt sizes are independently checked, not lock-bound.
- `package`, `current`, `next` designate one matching strictly
  forward stable literal pin. The platform wheel tag sequence must be
  identical. Parser-bound literal spans reconstruct the candidate from
  the original raw manifest at the selected pin and the original lock
  at the existing requires-dist specifier, leaf version and corresponding
  wheel URL/hash fields. Unrelated byte/metadata/format changes hold.
  Both original and candidate are fully parsed separately.

Inputs are bounded to 256 KiB per source text, up to 32 wheels and 64
KiB per compressed independent receipt per side, and 8 MiB total wire
input. The native review hashes and checks ZIP magic of independently
supplied archive bytes, but does not inflate, parse package metadata,
fetch the repository, invoke UV, verify registry provenance or authorize
any write. Success distinguishes `lock_hash_bound: true` and counts
of exactly matched supplied wheel hashes from `lock_sizes_bound: 0`.
`runtime_verified`, `source_verified`, `archive_metadata_verified`,
`artifact_verified`, `portable`, `publication_authorized` remain
false. The existing no-hash local mirror inspector, generic companion
ownership and remote staging guards are unchanged.

The frozen actual capture above can be consumed by the independent
actual witness and native comparison:

```sh
python3 -B scripts/uv_https_mirror_reference.py --uv FIXED_UV_0_13_15 \
  --node PINNED_NODE_24_22_3 --python FIXED_PYTHON_3_12_16 \
  --binary RENOVO --review-binary RENOVO --check-capture
```

### Separate strict local external-mirror before/after pair review

`review-uv-leaf-lock-pair` accepts the same bounded named tool and
original/candidate source/receipt snapshot shapes as the HTTPS pair
above, but **authority must be exactly `../mirror` and no index field is
allowed**. Both input snapshots must independently meet the original
strict virtual-root leaf schema and exact path-only ordered wheel roster.
The complete independently supplied old/new compressed wheel receipts
are checked, including digest uniqueness across the selected release
versions. The selected stable pin must move strictly forward and the
wheel tag identity sequence must remain identical. Shared pure
parser-bound raw literal span reconstruction verifies the candidate
changes only the selected manifest dependency, lock requires-dist and
leaf version, and corresponding wheel filename paths. Unchanged
comments/other bytes are preserved; alternate authorities, unrelated
bytes and changed wheel tag rosters hold.

This mode reports `supplied_receipts_sha256_verified` but
`lock_hash_bound: false`, `lock_hashes_bound: 0` and
`lock_sizes_bound: 0`: the actual local find-links lock has neither
wheel digest nor size, cannot authenticate any mirror file and is not
portable. All source/metadata/runtime/artifact/portable/publication
flags remain false. Neither existing single-snapshot local inspection
nor the distinct hash-bound HTTPS pair or generic artifact/write
authority is broadened.

The independent fixed actual local fixture and candidate wire comparison
can be replayed using the already pinned UV wheel executable and
Python 3.12.16:

```sh
python3 -B scripts/uv_leaf_schema_reference.py --uv FIXED_UV_0_13_15 \
  --python FIXED_PYTHON_3_12_16 --check-capture \
  --uv-sha256 47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4 \
  --binary RENOVO --review-binary RENOVO
```

Final combined exact native evidence: official Rust 1.101.0 targeted
Nextest **588/588 pass**, 13 skipped across ten binaries, including
both distinct pair CLI contracts, the previous local inspector, Helm
and Yarn/companion regressions. Targeted Clippy `-D warnings`, fmt and
diff checks passed. Immutable linked executable SHA-256:
`c22318eadb98440127006ea9c6629ea2b72eb7ec8412fe12252149eb209c779e`.
Actual linked source SHA-256s: HTTPS pair
`d0879e54f8c4e38e8b271f45cd5e9a0e1fdd91bd57cbd89e97074e991f4af1bb`,
local pair
`46a60f079bc87bd4491fdfd91602b37093012a3ec85792ff76b2e463006a637b`,
shared exact raw-span checks
`f0e0b06bbff63f102449160b30e4dfd1d37b777a46a21ce416a6502ad8287891`.
Both actual independent fixed runtime comparators ran against that
exact executable.

- Actual relative local mirror raw fixture matched the frozen capture;
  old/new locked repeats 2, stale held 1. Existing native observation
  matches 2 and holds 3. New local pair matched 1 before/after, six
  independent receipt byte identities, **zero lock hash/size binding**;
  stale, missing receipt, cross-release digest reuse, alternate source
  held 4.
- Actual private HTTPS PEP503 fixture again matched the frozen capture;
  two actual updates, two locked repeats and stale hold 1 preserving old
  bytes, nine private fixture requests including three ranges, two Linux
  artifact paths only, no-CA held before HTTP 0. Existing old local-only
  inspector held both HTTPS scopes. New HTTPS pair matched 1, exact
  separate index/lock/supplied wheel digest binding 6, **zero lock size
  binding**; stale, missing receipt, substituted independent archive and
  conflicting independent index digest held 4.
- All actual install/build/external-registry counts remained zero,
  and metadata/source/runtime authenticity, portability, artifact and
  publication flags intentionally remain false.

Static Python 3.12 and 3.13 UV fixture checks each passed 5/5. The
separate runtime tests and raw-span/receipt checks do not imply general
solver equivalence, archive content metadata authentication, or any
registry, Git branch or publication authority.

### Pending typed local private HTTPS pair

The existing HTTPS read-only inspector retains its report and authority
scope. A separate base-bound request wraps the same complete receipt
under `review` plus exact `revision`, as shown in
[the observed pair fixture](../tests/support/uv_https_leaf_local_review.json).
Only the independently exercised synthetic TLS authority
`https://wheels.example.invalid:18443/simple` qualifies for this new typed
local route. The byte- and hash-bound original/candidate pair, exact
index/metadata receipts and fixed tool identity are rechecked; no
network connection, registry authorization, production source
provenance or archive metadata certification is implied.

`verify-uv-https-leaf-lock-pair BASE_SHA`,
`branch-uv-https-leaf-lock-pair BASE_SHA`,
`stage-check-uv-https-leaf-lock-pair BASE_SHA TREE_SHA COMMIT_SHA` and
`restore-uv-https-leaf-lock-pair BASE_SHA TREE_SHA COMMIT_SHA` bind the
complete committed root `pyproject.toml` and `uv.lock` pair. Both
candidate blobs must exactly match; only these two regular content
modifications are allowed. Nested projects, hidden UV/alternate Python
configuration, local archive paths, aliases, symlinks, submodules and
nonportable entries are held. Existing generic stage and recovery hold
remain unchanged and local withdrawal remains available. This is not a
remote publication authority. The local find-links read-only pair lacks
lock-bound artifact hashes and is not admitted through this boundary.

The typed candidate needs official native tests and actual fixed private
TLS source plus local Git lifecycle replay (optional `--typed-binary`
on the existing isolated reference wrapper).

## Fixed private HTTPS leaf typed local lifecycle actual verification

Exact production `58e970fcde8e03e48602f7a5aad73b7cdb5eb6c58628a7e56e724b4743c41868`,
official Rust 1.101.0 isolated fresh E target: targeted library and four
UV test suites plus companion guard **628/628, 13 pre-existing skips**;
same targeted Clippy with `-D warnings` passed. Native binary SHA256
`7db5a3b4be947be6cda5890f06dcf5d92cf29aa66eda0a9cfb27da1d1286f327`.

Actual uv 0.13.15 binary hash
`47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4`,
Python 3.12.16 and existing fixed Node reference reproduced the exact
previously captured private synthetic HTTPS solver, receipt and lock
bytes with `--check-capture`. The independent native and read-only
pair checks and newly sealed typed local lifecycle ran using that
exact native binary. Raw bounded synthetic
[actual result](../tests/support/uv_https_typed_actual.reference.json)
SHA256 `ecb8fd57666660e6f3bf03311e5f7852ee55c98672820018d05cc07d2cd53540`.

- Two source updates, two frozen identical repeats, one stale hold; no
  package installations, builds or external registry requests.
- Private fixture TLS preflight; nine fixture requests (three range
  requests), missing private CA held without HTTP requests.
- Existing ordinary inspector held both HTTPS entries. Separate strict
  reviewed read-only pair checked six lock hashes, zero lock sizes;
  stale, missing receipt, independent index hash and substituted archive
  controls held.
- Type-bound local actual two branches, two stage checks, two restores;
  six incomplete receipt controls and four generic stage/restore holds.
  This does not authorize a remote stage or claim actual public registry
  provenance or installed execution.

This bounded private synthetic solver/typed fixture passes locally. The
separate hosted Reference local find-links UV schema replay is currently
red at its namespace preflight; its diagnostic and host support remain
open. Local success does not override that hosted result.
