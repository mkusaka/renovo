# Original wildcard peer and Node engine source scope

Fixed Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, source-only.
The exact original public ESLint/Pi config, manifest and lock bytes and
ordered full 793/796-rule policies are checked. All release catalogs,
latest tags, deprecation and LTS response flags are finite synthetic
observations. No registry, actual Node runtime, worker, lock mutation,
artifact, external PR or operation is invoked.

```sh
python3 -B scripts/original_peer_engine_scope_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --sources fixtures/best-practices-audit/public-npm-current-sources.reference.json
```

This is the remaining root npm extraction outside the previous 19 ordinary
and one Pi pnpm tool declarations. The four original wildcard peers are
ESLint `@typescript-eslint/parser`, `eslint`, `typescript` and Pi
`@earendil-works/pi-coding-agent`. All are exact manifest `*`, npm datasource
and versioning, enabled by source, and have **no** extracted `lockedVersion`.
Their source URL observations use the corresponding exact real direct
sibling package version from the public metadata fixture, not a claimed
installed peer or actual peer registry release history. The original
ESLint explicit root `rangeStrategy: bump` applies even to these three
wildcard peers; the Pi wildcard peer instead uses the source manager's
`widen` default. Those are different raw lookup semantics.

| Controlled peer response | ESLint `bump` raw current | ESLint filtered candidate count (per peer) | Pi `widen` raw current | Pi filtered count |
|---|---|---:|---|---:|
| base | oldest admitted sibling label | 3 | highest matching major | 0 |
| latest lower | oldest | 1 | latest patch | 0 |
| latest absent | oldest | 3 | highest major | 0 |
| highest deprecated | oldest | 2 | highest nondeprecated minor | 0 |
| all deprecated | oldest | 3 | highest major fallback | 0 |
| prerelease latest | oldest stable | 1 | highest patch stable | 0 |
| direct sibling version absent | next patch | 2 | highest major | 0 |
| only prerelease | no current | 0 | no current | 0 |

Across 32 peer lookups there are **45 filtered source candidates, zero
source lookup updates, zero selected peer branches**: the actual
pure npm `getNewValue` produces null for every observed `*` candidate in
these bump/widen strategies. The four only-prerelease responses result in
`invalid-value`. This is not a generic peer-disable rule or proof that
other peer ranges never need widen/replace updates. It is not valid to
substitute a direct sibling's actual lock version for an absent peer lock.

## Original Pi Node engine

Pi actually declares `engines.node: ">=22.18.0"`, enabled, tool rather than
ordinary npm dependency, `node-version` datasource, Node versioning,
`update-lockfile` source range strategy, no extracted lock/current runtime
version. A finite range-selected raw current is not an installed Node
runtime. The fixed source versioning uses both its LTS schedule and
explicit release-stability evidence. Source Node26's LTS gate is strictly
after the pinned start instant `1793145600` (UTC seconds).

| Finite Node source scenario | Raw lookup current | Source selected proposal |
|---|---|---|
| Stable admitted catalog | `v26.0.0` | none |
| Higher ordinary non-LTS release | `v27.0.0` | none |
| Next-major prerelease | `v26.0.0` | none |
| Only releases below declared range | absent / `invalid-value` | none |
| Sole satisfying release | `v22.18.0` | none |
| Same-major prerelease before LTS start | `v26.0.0` | ready minor |
| Same-major prerelease exactly at LTS start | `v26.0.0` | ready minor |
| Same-major prerelease one second after LTS start (stable current flag) | `v26.0.0` | none |
| Explicitly unstable current release after LTS start | `v26.0.0` | ready minor |
| Same-major candidate one second before release-age threshold | `v26.0.0` | pending minor |
| Same-major candidate exactly at release-age threshold | `v26.0.0` | ready minor |

The five observed Node proposals and branch memberships are exact: source
release **`v26.1.0-alpha.1`** maps to manifest new value
**`26.1.0-alpha.1`**, source update type minor, non-major bucket,
`isLockfileUpdate=false`, and independent `renovate/node-26.x` singleton
(no group name/slug, source automerge true, platform false, PR mode). The
actual in-memory `updateDependency` result changes only the old quoted
engine value to that exact prerelease, removing the old `>=` range. This
behavior is surprising but is source evidence; do not silently normalize
it to a preserved floor or declare it an always-noop engine.
`update-lockfile` strategy does **not** mean that this source change is a
lockfile-only update. The `606600` second effective source age (7 days +
30 minutes) produces one pending proposal just before and a ready one at
threshold. The source input has no actual installed runtime observation
or actual target release provenance. Any native review must keep a future
artifact/runtime/authority gate separate, notably for a prerelease floor
replacement.

Total: **5 actual extracted identities; 43 actual source lookups; 50
filtered candidates; 5 lookup proposals and 5 corresponding branches**,
5 `invalid-value` cases (four peer controls and one engine control), and
43 separately generated maintenance proposals. The actual source output and
pure candidate values, branch flags/identity and exact in-memory preview
bytes were compared to independent finite expectations. The native
ordinary source-catalog mode's npm direct declarations do not consume
these peer/engine rows; native original peer/engine conformance and actual
runtime/artifacts remain separate open work.

## Runtime constraint observation and native finite stage

The extended fixed source probe additionally calls the actual pure
`getNodeUpdate` against the five source updates; all five target runtime
constraints are exactly the returned manifest value, `26.1.0-alpha.1`,
with null on the non-update cases. The actual source reports the candidate
filter defaults `respectLatest=true`, `ignoreDeprecated=true`,
`ignoreUnstable=true`, `maxMajorIncrement=500`, absent allowed versions
and follow tag for all five identities. No runtime is executed.

`renovo inspect-best-practices-peer-engine-stage` is a separate read-only
same-basis entrypoint. It requires the exact original profile digests,
old strict lock graph, actual corresponding direct sibling identities for
the four wildcard peers, and the exact original Node engine declaration.
A submitted sibling lock/source version is **not** an extracted lock of a
peer or an actual Node runtime. The input contains ordered raw release
metadata with an observation clock for each declaration and an explicit
trusted maximum age. Individual clocks are retained: the combined report
is not evidence that all observations happened simultaneously. Missing,
unobserved, stale, future, malformed, or noncanonical source metadata
holds or rejects; an observed raw range with no matching current returns
the source's finite `invalid-value` skip distinctly. All original rows
must be reviewed before any merge-intent preview is emitted.

Candidates use the raw source minimum/maximum current resolution without
an installed fallback, shared source metadata filters, and known original
wildcard-no-value semantics. Node releases require the source `v` prefix
and explicit stability flag, observed absence of a latest tag, and no
npm-only deprecation field. Only the measured same-major prerelease
replacement lane with one admitted engine candidate supplies a finite
source proposal; other advancing engine patterns are held. That proposal
has the exact in-memory engine manifest edit and independently modeled
age/branch flags. Runtime/tool availability, old process version, new lock
or artifact generation, actual execution, ordinary cross-stage branch
collisions and authority are not covered by this entry point.

```sh
python3 -B scripts/original_peer_engine_native_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --sources fixtures/best-practices-audit/public-npm-current-sources.reference.json --binary target/debug/renovo
```

The independently prepared native comparator covers 43 unique source
lookups, 50 source filter results, five engine previews, five invalid-value
skips and 33 negative/identity controls. Standalone concrete testing of
production `release_metadata/peer_engine/current.rs` passed 1/1. Its
SHA-256 is `f84a608827770bd4a8cd2269ea26948bc38ef03c4f09ba06efd81e3c404b45e1`.
Exact native Ohm 1.100.0-18 combined peer/engine and opt-in workflow
inventory build on 2026-12-31: **606/606 targeted Nextest passed, 13
environment skips**, Clippy `-D warnings` passed. Actual pinned
source/native comparator: **43 unique lookup rows, 50 filtered candidates,
5 engine previews, 5 invalid source skips, 33 negative/identity controls,
26 distinct observation identities, zero differences**. The independent
source runtime constraint evidence remained exact. Immutable checked
binary SHA-256 `92d47e06d6543bf9b1b3ba7591749c9a5a6df09315a3ca6f9428d0b3cbc38a6f`.
The actual old/target runtime and artifact/worker authority boundaries
remain explicitly unverified.

The same immutable combined peer/engine + workflow binary also passed all
ten prior cached source/native replays: ordinary patch/mixed/major, raw
pin, maintenance, replacement, Actions, raw metadata, explicit ordinary
release catalog (247/428/35+1 hold/87 and 6 legacy exact bytes), and
packageManager (19 scenarios/28 proposals/28 negative controls). A
benchmark-quiet interruption of the final two comparisons was not counted
as success; both were rerun on the same immutable binary and passed.
