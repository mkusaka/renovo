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
