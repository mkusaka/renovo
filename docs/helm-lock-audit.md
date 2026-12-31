# Helm Chart.lock boundary: fixed-source audit

Scope: read-only design for a v2 chart with a sibling Chart.lock. No Helm
runtime, chart package downloads, package/registry execution, candidate
writes, or new native behavior was performed in this audit. Generic
manifest/lock protection remains in place.

## Renovate reference

At the prepared fixed Renovate source, `lib/modules/manager/helmv3/index.ts`
delegates Chart.lock maintenance to the package manager. The artifact updater
(`artifacts.ts`) skips when neither updates nor lock maintenance are
requested, and skips when no sibling Chart.lock is present unless the explicit
`helmUpdateSubChartArchives` option applies. It loads package and lock
repository definitions and registry aliases, resolves the Helm tool
constraint, executes repository initialization/OCI authentication and
`helm dependency update`, then compares lock text ignoring the quoted
generated timestamp line. Actual subchart archive additions/deletions in the
immediate charts directory are a separate post-update option.

The extractor requires v2 apiVersion and chart name/version, and treats
missing repository, local file, OCI, git and unresolved alias cases
differently. The native broad text extractor currently observes literal
semantic version rows, excludes file/OCI repositories, and does not encode
all of those v2, repository or alias semantics. Thus this new artifact
design must not grant ordinary extraction results independent lock authority.
The Renovate `oci_1*.lock` and `oci_2*.lock` fixtures use the same mock
digest while changing versions; they are not proof of Helm's real digest.

## Independently fixed Helm source

Read-only official Helm v3.19.0 files and immutable Git blob IDs:

| File | Blob SHA |
| --- | --- |
| [internal/resolver/resolver.go](https://github.com/helm/helm/blob/v3.19.0/internal/resolver/resolver.go) | `b6f45da9e2ea342e85cade524993b2cd1bf425be` |
| [pkg/chart/dependency.go](https://github.com/helm/helm/blob/v3.19.0/pkg/chart/dependency.go) | `eda0f5a89d35027c81e783c947df5d97b00dcfe7` |
| [pkg/downloader/manager.go](https://github.com/helm/helm/blob/v3.19.0/pkg/downloader/manager.go) | `cc7850aae4bde0043888bd54a66b9833647dddb5` |
| [internal/resolver/resolver_test.go](https://github.com/helm/helm/blob/v3.19.0/internal/resolver/resolver_test.go) | `a798521751fb47ab07ba36a32b5ecd67f3574a0d` |
| [pkg/chart/loader/load.go](https://github.com/helm/helm/blob/v3.19.0/pkg/chart/loader/load.go) | `a68a05aa9a3db03416b046179865cc2b2ea266fe` |

Helm's resolver digests the JSON serialization of a **two-element ordered
array**: the original dependency array and the resolved lock dependency
array. The fields in the plain supported shape are ordered name, version,
repository; Go's struct encoding also conditionally includes condition,
tags, enabled, import-values and alias. The digest is SHA-256 with the
sha256 prefix. The digest deliberately changes when the request constraint
or lock version changes, even if another part is equal. The lock digest
does not authenticate the actual downloaded chart archive bytes.

For Helm v2 charts the downloader has a distinct legacy digest fallback,
and aliases can mutate request repository values before the v3 hash is
computed. Helm's loader specifically loads Chart.yaml; the broader
Renovate Chart.yml pattern does not establish actual solver acceptance.
Build first checks lock consistency and repository availability, then
downloads charts. Update resolves, downloads/moves/deletes charts as
appropriate, recalculates the digest after potential local chart version
changes, and only rewrites the lock when its digest changes. This is
broader behavior than a pure lock byte proposal.

A bounded, independent Python compact-JSON/SHA-256 reconstruction matched
the exact published upstream test vector (single alpine 0.1.0 dependency
with localhost test repository):
`sha256:fb239e836325c5fa14b29d1540a13b7d3ba13151b67fe719f820e0ef6d66aaaf`.
No Helm binary or upstream test execution was performed. Additional inert
two-row source-derived vectors (fixture-a 1.0.0, fixture-b 2.0.1, both
https://charts.example.invalid/stable; target fixture-a 1.1.0):

| Input combination | SHA-256 |
| --- | --- |
| original + original lock | `8992d54234999fba026cb2c1eeba2c021fc2fec3d128428c67a4c268dd920b5b` |
| updated + updated lock | `f9b75f9830a70904138e28403b0fece49e649b65736848fe3b514225a16d549e` |
| updated + stale original lock | `fbbd2fc4790172b6e88866b44c000dc746819ec553a32b4e7aedbafe438e4b85` |
| original + reordered lock | `0290b0d1653e210526bfa9dc95e08d804902de0855a135b6299e05803fdc94b7` |
| original request with fixture-a ^1.0.0 + original lock | `019a5c097e4daa5ed19a8008b0e9559f431fe8c87d877bda19c62b4ed3472c0b` |

## Bounded candidate design (not implemented)

- Read-only explicit canonical v2 Chart.yaml/Chart.lock digest inspector and
  exact existing standalone dependency pin proposal. Restrict to plain
  bounded ASCII names, stable literal three-part versions, explicit
  canonical HTTPS repository identity, exact ordered unique rows; use
  serialized typed struct ordering, not sorted arbitrary JSON maps. Reject
  noncanonical/ambiguous YAML, duplicate/missing fields, aliases, local,
  OCI, imports/conditions/tags/optional enabled flags, range/wildcard
  constraints, nested chart dependencies and chart archive maintenance.
- Bind original manifest and lock to source SHA-256 plus exact upstream
  digest. Bind each target/non-target row to an exact complete ordered
  receipt independently establishing repository/name/version/index entry
  and chart archive digest and metadata. A hash of Chart.lock is not the
  hash of the artifact. Verify target changes only, complete peer row
  preservation, version order and graph closure.
- Hash the exact candidate manifest and selected lock array as Helm does.
  Preserve unrelated source bytes; do not invent an actual generated
  timestamp. A read-only projection may retain the original annotation
  while the comparator separately ignores timestamp when matching actual
  update semantics. Any future local write may only consume exact reviewed
  candidate bytes after actual solver/frozen acceptance, not guessed output.
- Actual fixed official Helm tool acceptance must separately authenticate
  archive/checksum, use only synthetic packaged charts and an isolated
  local/cached repository fixture without real credentials/registries or
  install/apply, and observe real dependency update/build acceptance,
  lock/archive bytes and failed stale/wrong-artifact cases. A source-only
  digest check or the pre-existing mock artifacts is insufficient. If the
  environment cannot provide the required isolated offline repository
  transport, report that runtime gate blocked; do not use an external
  registry as a workaround.
- Existing `providers/solver_companions` and committed
  `git/solver_companions` hold ordinary v2 sibling Chart.lock and legacy
  requirements.lock owner edits, including omitted committed companions,
  direct lock custom edits and generic stage/restore. Keep all such
  boundaries and read-only planning unchanged until a separate verified
  receipt mode is approved. No archive generation, generic remote stage
  or legacy digest permission follows from this audit.

## Native strict read-only inspector (source candidate)

The independent `inspect-helm-chart-lock` command accepts a named
JSON object with `schema: 1`, `chart` (Chart.yaml UTF-8 text) and `lock`
(Chart.lock UTF-8 text). The exact admitted subset differs intentionally
from general Helm YAML:

- LF-terminated plain printable ASCII, bounded to 256 KiB per document
  and 128 distinct ordered dependency rows. No flow mappings, anchors,
  duplicate keys, additional documents, tab/CR/inline comment ambiguity.
  Full-line comments and blank lines are harmless; unsupported root
  metadata holds.
- Exact apiVersion v2, root name and stable exact root version, explicit
  ordered name/version/repository rows. Only literal three-part stable
  versions and canonical fully qualified HTTPS repository identities
  (no aliases/credentials/ports/query/fragment/local or OCI), no
  auxiliary dependency metadata. Canonical lock field ordering need
  not match source field ordering; row ordering and member identity must
  match exactly, independent of any digestically valid but inconsistent
  literal pin pair.
- One SHA-256 digest and valid quoted RFC3339 generated annotation in
  the lock. The generated annotation is validated but not hashed by
  Helm's dependency digest. The input file SHA-256 values are separate.

A success returns schema, count, both source file SHA-256s, the exact
Helm dependency digest, `consistent: true` and `artifact_verified: false`.
Errors hold without output bytes. It neither supplies candidate edits nor
executes Helm or opens a registry. The previously existing ordinary lock
and companion guards stay unchanged. New tests cover the official pure
digest and independent vectors, strict source/lock parsing, row order and
stale/malformed evidence. The source and runtime evidence is separated in the verification records below. General HTTPS solver acceptance remains a separate unmet gate.

## Independently fixed official executable (extracted, not run)

[Official Helm v3.19.0 release](https://github.com/helm/helm/releases/tag/v3.19.0)
at signed release commit `3d8990f` publishes the Linux amd64 artifact
[`helm-v3.19.0-linux-amd64.tar.gz`](https://get.helm.sh/helm-v3.19.0-linux-amd64.tar.gz)
and SHA-256 `a7f81ce08007091b86d8bd696eb4d86b8d0f2e1b9f6c714be62f82f96a594496`.
The exact compressed size observed and independently checked was 18,019,607
bytes. The downloaded complete official archive matched that published
digest. A bounded safe extractor checks the entire archive before extraction,
admits only its four exact entries (directory plus three regular files),
checks every member's exact mode/size/SHA-256, forbids links/sparse/special
entries and checks the complete 60,226,456-byte expanded roster. The Linux
x86-64 ELF binary SHA-256 is
`e4722a77de9df824214aaf19d43687c49f7cbcf3b107905acea002173777d486`.
Static `readelf` inspection reported ELF64 x86-64 with no dynamic section.
No Helm program execution, registry query, package/cluster action was
performed. Python 3.12 and 3.13 each passed three fixed storage/extraction
boundary tests.

```sh
python3 -B scripts/helm_tool_pin.py --archive VERIFIED_OFFICIAL_TGZ --output NEW_PRIVATE_DIR
```

The archive can be used in a future isolated local comparison with the
verified static executable mounted read-only and only the private synthetic
fixture writable. A real inert `file://../leaf` chart update and locked
build can be exercised without any network; that local source remains
outside the native HTTPS inspector's admitted scope. Separately, a canonical
synthetic HTTPS lock and its stale variant can distinguish actual Helm
digest validation from later repository unavailability using an empty
private repository configuration, `dependency build --skip-refresh` and a
no-route isolated network namespace. The consistent case must fail at
missing repository **after** digest validation; the stale case fails the
digest check itself. Neither conditional result is a successful HTTPS
repository artifact build. Complete HTTPS repository solving requires a
separately verified isolated local mirror transport; no uncontrolled network
fallback is permitted.

### Actual isolated runtime observations

```sh
python3 -B scripts/helm_runtime_reference.py --archive VERIFIED_OFFICIAL_TGZ \
  --node PINNED_NODE_24_22_3 [--binary RENOVO]
```

With the exact static Helm 3.19.0 executable pinned above, two disjoint
synthetic fixture directories passed kernel preflight (outer user/network
namespace and inner bwrap mount/PID/user/IPC/UTS; nested user namespaces
disabled; only fixed tool/Node/runtime readonly mounts and the private
fixture writable; no host workspace/home/config, network route, credentials,
capabilities, or cluster config). All actual dependency commands used
`--skip-refresh`, explicit empty repository configuration, synthetic inputs
and a no-route network namespace. No install/deploy/cluster command or
external registry was involved.

| Exact scope | Actual result |
| --- | --- |
| Inert local `file://../leaf` version 1.0.0 → 1.1.0 | two dependency updates and two locked builds succeeded |
| Actual local Chart.lock digest | both matched the independent ordered Go JSON/SHA-256 calculation |
| Local repeated builds | both lock bytes unchanged; both generated archives byte-identical and exact expected leaf metadata |
| Stale local requested version with original lock | rejected prior to update; original lock and archive unchanged |
| Canonical HTTPS fixture with consistent lock | actual Helm reached expected missing-repository error **after** digest validation |
| Same HTTPS fixture with stale digest | actual Helm reported out-of-sync digest **before** missing repository |
| Actual successful HTTPS solver/registry builds | **0**, deliberately not attempted |

The bounded archive inspection used the standard gzip reader followed by
a tar member allowlist. Python's streaming tar-gzip reader did not read the
actual Go-produced compressed header on its initial attempt, which is not
evidence of corrupt chart bytes; the final bounded gzip reader and strict
member/digest/metadata replays all succeeded. No native inspector was
invoked in this reference-only run; after the independent native build, the
optional binary flag compares that exact consistent HTTPS fixture and
stale/local authority holds. Python 3.12 and 3.13 each passed all nine Helm
static fixture/tool/runtime reference tests.

Actual file-only local packaging is explicitly outside the native HTTPS
lock-inspector scope. The HTTPS valid-digest outcome reached a later error,
not a successful frozen repository build. Both are useful independent
runtime observations, not general lock solver parity or artifact write/
publication authority.

### Native exact verification result

The combined source `5fdefcd93d7995bd2e6e2d934287fb200f1f3f0db4c11c4c1b310892bb669fdd`
passed official Rust 1.101.0 Nextest **625/625** (16 existing skips,
six binaries including library, Helm/uv/ownership/lookup/workspace) and
Clippy with warnings denied. The same private build directory supplied
new exact dependency-info entries containing both new lockfile modules,
and the new CLI help listed both new inspector commands. Formatting and
diff checks passed. Immutable native executable SHA-256
`5a142efe01aeb91f274d5ee488b2be15f8c9a1ccd452a089afd9a26293252319`.

The fixed actual Helm comparator with the exact new native binary completed:
actual two local updates/builds, exact lock and chart archive repeats,
and stale local hold, plus actual HTTPS consistent digest/missing repo
and stale digest failure. The native inspector independently reported
consistency for the canonical exact HTTPS fixture, held its stale digest,
and held the otherwise internally consistent local-file authority, all
without artifact verification or writes. Python 3.12 and 3.13 each passed
9/9 Helm fixture/extraction/runtime tests. Complete HTTPS solver parity
and typed local or remote artifact publication remain outside this
verified result.

### Private HTTPS solver witness (separate actual inert mirror)

A new isolated-runtime witness is possible without external networking.
A fresh user/network namespace preflight verified a distinct network
namespace with only loopback and no external IPv4 route. A private
loopback-only local socket roundtrip succeeded after enabling only lo in
that namespace. The subsequent bwrap sandbox drops all capabilities,
disables nested user namespaces, checks no-new-privileges and exact
loopback-only interfaces, mounts only the fixed Helm/Node/runtime files
read-only, an exact fixture-only hosts file and generated short-lived
synthetic TLS certificate/key read-only, an inert chart mirror read-only,
and a writable private fixture. Host workspace, credentials, host
network, other host configuration and cluster config are absent.

The initial no-capability TLS bind to low port 443 was denied. No host
sysctl, no retained network capability, and no external fallback was
used. The successful actual mirror used **private unprivileged
127.0.0.1:18443** in the same isolated namespace, with the exact fixture
name charts.example.invalid mapped only in that private hosts file and
a freshly generated synthetic CA. The TLS client preflight authenticated
that synthetic CA and exact index response; Helm's own repo initialization
also validated the fixture CA.

```sh
python3 -B scripts/helm_https_mirror_reference.py --archive VERIFIED_OFFICIAL_TGZ \
  --node PINNED_NODE_24_22_3 --binary RENOVO
```

The verified fixed Helm 3.19.0 binary SHA
`e4722a77de9df824214aaf19d43687c49f7cbcf3b107905acea002173777d486`
performed one synthetic HTTPS repo initialization, two exact dependency
updates (one selected stable pin changes from 1.0.0 to 1.1.0) and two
subsequent locked builds. Four downloaded archive sets matched the exact
independent synthetic archive SHA-256 bytes and expected filenames.
The old/new ordered lock digests matched the independent Go JSON/SHA-256
calculation. The locked repeat preserved exact Chart.lock bytes. A stale
manifest with old lock was held before **any private network request**.
All fourteen actual Helm HTTP requests were allowlisted paths within
the isolated synthetic mirror; external registry requests and cluster
actions were zero.

Separate negative fixtures received a deliberately missing archive, a
different valid inert same-version archive with an unapproved SHA-256, and
a wrong-version inert archive under the selected URL. The exact results:

| Negative | Actual Helm exit | Independent complete archive comparison |
| --- | ---: | --- |
| missing selected archive | 1 | held |
| wrong archive hash | 0 | held |
| wrong archive version | 0 | held |

This is a bounded observation of the fixed tool and inert fixture, not
general security-vulnerability or registry-authenticity evidence. It
illustrates why a solver exit code and dependency lock digest are not
independent chart-archive provenance. No negative archive was ever
authorized as a native artifact or publication candidate. The existing
native no-explicit-port inspector (exact verified binary
`5a142efe01aeb91f274d5ee488b2be15f8c9a1ccd452a089afd9a26293252319`)
held both actual high-port lock pairs as outside its stricter source
scope; no native write or registry authority changed. A future explicit
literal-port read-only scope and receipt-bound artifact verification
would be independent, bounded extensions. No general remote registry
solver, full Helm manager parity or release authorization is claimed.

### Explicit-HTTPS-authority before/after pair review

A separate read-only command, `review-helm-chart-lock-pair`, accepts a
strict JSON schema 1. Its authority is one canonical explicit HTTPS
repository including the actual nondefault port when present. Its
fields are demonstrated by the actual inert
[`tests/support/helm_https_pair.json`](../tests/support/helm_https_pair.json)
capture (SHA-256
`7c8d9370d9b3fb1fddcd673665db5b62e6f19be025eed9d59c34d7860d102526`).

- `tool` must identify the exact fixed official Helm 3.19.0 executable
  and archive above. Those are caller-attested identities, not evidence
  that the native command invoked or independently loaded Helm.
- `index` supplies the complete raw index bytes, SHA-256 and exact
  repository. Only the bounded observed plain YAML subset with one
  canonical absolute archive URL per stable literal release is admitted.
  Unused, omitted, duplicated, ambiguous or foreign rows hold.
- `original` and `candidate` supply exact raw Chart.yaml and Chart.lock
  plus their independent SHA-256 values. Both ordered dependency lists
  and Helm dependency digests must match independently. Exact explicit
  stable pins in the same order and authority only.
- `updates` identifies each strictly forward selected literal change.
  `trusted` includes one complete old/new package receipt per dependency,
  including unchanged dependencies. Each receipt binds canonical name,
  stable version, repository, archive URL, filename, SHA-256, compressed
  size, base64 encoded bytes and a caller-attested leaf metadata flag.
  Archive SHA-256/size/gzip magic is checked against supplied bytes and
  the independent index. The compressed bytes are not expanded or
  interpreted as chart metadata by the native review. All distinct
  release digests must be unique; unchanged receipts must be identical.
- Independent byte reconstruction requires the candidate manifest and
  lock to differ only at the selected version literal spans, lock digest
  and valid caller-supplied generated timestamp. No unrelated metadata
  changes, reformatting, or hidden dependency changes are authorized.

Each text input is bounded to 256 KiB, each archive to 1 MiB compressed,
aggregate archive base64 to 12 MiB, and stdin to 16 MiB. Arrays and rows
are bounded; unsupported YAML/semver/file/OCI/alias/multi-repository
shapes hold. The existing no-explicit-port inspector's semantics are
unchanged. The reviewed byte digest result does **not** authenticate
registry/source provenance, actual solver invocation, compressed content
metadata or publication. `runtime_verified`, `source_verified`,
`archive_metadata_verified`, `artifact_verified`, and
`publication_authorized` are always false. Ordinary companion guards,
Git local and remote write paths, worker and registry authority remain
unchanged.

Reproduce the *independent actual tool* and native wire comparison using
the exact fixed Helm archive and Node runtime, a fresh private
loopback-only fixture and the candidate native binary:

```sh
python3 -B scripts/helm_https_mirror_reference.py \
  --archive VERIFIED_OFFICIAL_TGZ --node PINNED_NODE_24_22_3 \
  --binary RENOVO --review-binary RENOVO
```

Final exact native evidence, after the Clippy-only question-mark style
change: official Rust 1.101.0 targeted Nextest **579/579 pass**, 13
skipped across eight binaries, and targeted Clippy `-D warnings`,
fmt/diff passed. Actual linked pair source SHA-256
`ffefaaf3ad3793e226064f55e1457b0efd5fa077665ca826581a3c053f646537`
and immutable native executable SHA-256
`68b9371fc053e31bfe96346820d5a447038af9249941a4b0cd2732d8febf722e`.
Python 3.12 and 3.13 each passed all 12 Helm fixture/extraction/runtime
static tests, including the fixed captured archive metadata check.

Replayed on the exact executable, the fresh private actual Solver
witness again completed two updates, two locked builds and four exact
archive sets, with 14 local fixture-only requests and no external
registry/cluster access. The pair review independently matched the
complete actual source/lock/index receipt once and held four independent
negative variants (wrong-hash, wrong-version, stale lock and missing
archive receipt). Old no-explicit-port native holds remained 2. The
separate file-only and missing-HTTPS-repository witness repeated unchanged:
two actual updates/two locked builds, native consistency 1, stale and
local authority holds 2. This is a tested bounded read-only projection,
not a general solver, authenticated metadata or publication permission.
