# Original Pi packageManager: source candidate, runtime and dual-lock boundary

Source-only comparison against Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
The exact public Pi config, manifest and lock are content-hash checked,
with the full original 796-rule source policy and exact current-version
public npm source metadata. Target releases, publication times and latest
tags are controlled synthetic claims. No registry, actual pnpm execution,
lock artifact generation, external PR or deployment is performed.

```sh
python3 -B scripts/pi_package_manager_scope_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --sources fixtures/best-practices-audit/public-npm-current-sources.reference.json
```

The real npm extraction identifies `packageManager: pnpm@12.26.0` as
`depType=packageManager`, name/package `pnpm`, npm datasource and npm
versioning, a **tool** rather than an ordinary dependency. Source config
and old manifest runtime resolve to `12.26.0`, with lockfile-format fallback
`>=9`. The exact old public lock has **two** YAML documents. The first is a
separate environment/tool graph with `packageManagerDependencies.pnpm`
specifier/version `12.26.0`, 17 package records, 17 snapshots and 16
platform optional dependencies from the pnpm snapshot. The second is
ordinary app graph; no pnpm tool importer there. The actual pinned
`getPnpmLock` reads the last document (version 9); the extracted
packageManager has **no** ordinary `lockedVersion`. That absence must not
lose the literal current runtime identity. Old tool selection is not the
same as an installed app dependency or new tool archive verification.

The initial 12 source scenarios/13 mocked lookups produce 18 ordinary lookup
proposals, 30 flattened proposals and final branches (including one
independent `renovate/lock-file-maintenance` per scenario), with 16
packageManager singletons. The source applies `rangeStrategy=update-lockfile`
before lookup for this exact packageManager, but updates are exact literal
manifest new values equal to target versions, and `isLockfileUpdate=false`.
Do not confuse source strategy with a lock-only update, ordinary importer
record update, or no manifest edit. Source all checked pnpm candidates have
minimum age 606,600 seconds (seven days plus 30 minutes), automerge true,
platform automerge false, PR mode, no `groupName`/slug, independent
`renovate/pnpm-12.x` and `renovate/pnpm-13.x` branch identities.

| Scenario | pnpm selection |
|---|---|
| unchanged | none |
| patch missing/just-before age | pending `12.26.1` |
| patch at/just-after age | ready `12.26.1` |
| ready patch, higher pending minor, ready major | patch + pendingVersions `12.27.0`; independent ready major |
| all nonmajor pending, major pending | pending minor `12.27.0`; pending major `13.0.0` |
| ready minor, pending major | ready minor; pending major |
| current release absent from finite response | literal current stays `12.26.0`; ready minor and major |
| prerelease and lower latest-tag controls | ready patch only |
| actual `oxlint` dev candidate included | pnpm branches remain separate from both dev branches |

The source pure `updateDependency` function produces in-memory Pi
`packageManager` manifest previews that **exactly** replace the one old
quoted literal with `pnpm@<target>`; the other original manifest bytes are
unchanged. The branch's lock path is the actual `pnpm-lock.yaml`, but
package-manager release-age sync is false and the source passes no derived
age duration. The native read-only review should distinguish source
candidate eligibility and branch/manifest preview from actual artifact
validation. Source `generateLockFile` selects an upgrade's explicit pnpm
`newVersion` before falling back to the old manifest / lock constraint;
this is read-source evidence, not actual runtime execution. A later
artifact gate must independently provide and verify the exact target pnpm
tool and environment, regenerate and validate the first tool/platform
graph and second app graph, check unrelated changes/restore/replan and
keep authorization separate. The existing native `project_document`
validates/preserves the old tool document for direct-graph edits; it does
not establish a target runtime graph or approve a packageManager update.
The observed old graph and in-memory manifest preview cannot fulfill that
gate. Source-only tests do not establish native original-profile parity.

## Expanded source metadata controls and native finite tool stage (verification pending)

Seven added fixed-source scenarios use the same exact actual current
packageManager identity and full raw original policy. Explicit observed
absence of `latest` and a tag older than the literal current both retain
minor + major candidates. A clean observed current excludes deprecated
targets (minor only); when that current is deprecated or absent source
retains the deprecated target (minor + major), with the literal current
once again fixed at `12.26.0`. An explicitly unstable target is excluded
from a stable current (minor only), and the explicit unstable-current
control chooses its stable patch and independent stable major under npm's
same-core unstable rule. No candidate release or runtime is asserted to
actually exist. The expanded fixed source total is **19 scenarios, 20
mocked lookups, 30 lookup proposals, 49 flattened proposals/final branches
(including 19 independent maintenance branches), 28 packageManager
manifest previews**. All initial 12 controls are retained. Exact source
assertions including source branch identity, age/flags, old dual graph and
in-memory manifest byte differences passed.

`renovo inspect-best-practices-package-manager-stage` is a separate
read-only substantiation of the exact Pi `pnpm@12.26.0` candidate scope,
with the same full `ReviewBasis`. It requires the actual original
config/manifest/lock digests and checks the old application graph using
the existing strict direct graph validator, and the **separate** old
tool document via the existing `project_document` tool-graph validator.
The native report explicitly binds each old YAML document's digest, checks
the exact first tool pin and 17/17 records + 16 optional platform edges,
and checks that the second app document is the actual one with no tool
importer. This is old graph evidence, not evidence of the installed
process or target runtime.

Input has `profile`, `observed` (`basis`, `origin`, `now`,
`declared_runtime`, exact source context and observed finite `response`)
and `trusted` (same-basis existing `policy`, separately supplied maximum
response age). The response schema is shared with the explicit ordinary
source-catalog mode: explicit response time, latest present/observed
absent/unobserved, and ordered canonical SemVer raw release rows with
explicit timestamp/deprecation/stability fields. Stale/future/unobserved
response, unobserved source/latest, empty observations and unsupported
version labels hold; conflicting current/source/profile and duplicate
raw releases reject. No actual latest or response authenticity is
verified. The old trusted runtime must still be `pnpm@12.26.0`; a caller
cannot replace it with a proposed target runtime as a permission.

Review the full original pre-lookup and post-source candidate policies,
source `update-lockfile` range setting, 606,600-second age, fixed candidate
filter defaults, and no group override. Literal `12.26.0` remains the raw
current even if its raw release metadata row is known absent. The shared
source filter runs before the independent major/nonmajor age buckets,
which select highest ready or latest pending with higher pending labels
visible. A proposal's branch identity is `renovate/pnpm-<major>.x`; the
existing literal provider generates the exact in-memory manifest edit,
independently checked to change only `packageManager` semantically.
Original source `isLockfileUpdate=false` despite `update-lockfile` remains
explicit. An old runtime plus source merge-intent preview is not target
runtime permission. The proposed exact target runtime constraint, old
lock path and unsynchronized manager-age outcome are reported, with actual
new tool archive/execution/authorization, new tool graph and app graph,
artifact validation, ordinary branch collision and provider work explicitly
unverified. There is no lockfile edit, Git commit, tool startup or network
operation in this entry point.

```sh
python3 -B scripts/pi_package_manager_native_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --sources fixtures/best-practices-audit/public-npm-current-sources.reference.json --binary target/debug/renovo
```

The actual native comparator passed all 19 fixed-source scenarios and
28 selected/pending packageManager proposals, exact in-memory manifests
and dual old-document hashes, 28 negative/freshness/identity/target
runtime authority controls. The pure extra production selection source
`composite/release_metadata/package_manager/selection.rs` SHA-256
`d0a917c367f2711d0f742ab7297c6c7950819e4ce491d6dbf5dd2e0b95769a0e`
passed direct standalone concrete testing (1/1). The existing explicit
source-catalog pure freshness/filter implementation is reused without
modifying its verified source. Exact Ohm 1.100.0-18 targeted Nextest on
2026-12-31: **605/605 passed, 13 environment-dependent skips**; Clippy
`-D warnings` passed; package dep-info identifies the exact C worktree.
Native/source dedicated comparison: **zero differences, 19 distinct
observations, 28 proposals, 28 negative/identity controls**. Immutable
review binary SHA-256
`dcd87ad9ce92a5e18cbe8fe883831ac98bc011c1fe4d6004355aea57c4621671`.
Actual target runtime, tool/application graph and artifact/authority
remain separate incomplete boundaries.

The same immutable actual PM binary also passed the nine prior native
replays: ordinary patch/mixed/major branches, raw pin, maintenance,
replacement, Actions, raw timestamps/abandonment and explicit ordinary
release metadata (247/428/35 current-drift + 1 prerelease hold / 87 member
rows, 28 negative controls and 6 legacy exact-byte controls). No earlier
review boundary was weakened.
