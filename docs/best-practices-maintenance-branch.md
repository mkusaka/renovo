# Original best-practices maintenance branch source evidence

Status: source evidence and native finite proposal review (below). It is not a generated
lockfile, complete repository plan, SCM status, or write authorization.
Reference: Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
The two original raw configurations, manifests, and lock files are read via
the pinned public-corpus hashes; the exact full ordered packageRules digest
is checked. No network, commands from packages, registry requests, package
manager or provider execution are required.

```sh
python3 -B scripts/maintenance_branch_intent_oracle.py RENOVATE_ROOT PUBLIC_CORPUS
```

`--show-rows` includes the raw source-projected results. The fixed oracle
uses actual `extractPackageJson`, `flattenUpdates`, `branchifyUpgrades`,
`isScheduledNow`, `calcLimit`, and `calculatePackageManagerMinimumReleaseAgeMs`.
The 15 configurations (2 hash-bound originals and 13 synthetic controls)
produce 13 maintenance proposals and 143 schedule decisions at explicit
instants (seven UTC/Monday/monthly and four Asia/Tokyo boundary controls).
Two-stage packageRules match traces are independently compared against
actual `flattenUpdates` results; neither original full catalog applies a
rule to the maintenance update.

| Source property | ESLint original (Yarn lock) | Pi original (pnpm lock) |
| --- | --- | --- |
| Branch | `renovate/lock-file-maintenance` | same |
| Proposal update identity | `package.json`, manager `npm`, maintenance true; **no dependency, datasource, target version or new declaration value** | same |
| Source schedule | `* 0-3 * * 1` UTC (Mon 00:00 inclusive, 04:00 exclusive) | same |
| `updateNotScheduled`, `recreateWhen` | true, always | same |
| Auto-merge, platform, type | false, true, PR | true, false, PR |
| Repository concurrency/hourly | 0/0 (unlimited policy) | 10/2 |
| Dashboard and PR-approval flags | false/false | false/false |
| Post update options | `yarnDedupeHighest` | empty |
| Configured branch minimum release age | `7days` | `7 days` |
| Manager minimum age / sync | `3 days` / false | `3 days` / false |
| `calculatePackageManagerMinimumReleaseAgeMs` | null (no synchronized minimum passed by Renovate) | null |

The branch proposal is independent of schedule eligibility and actual lock
presence. A synthetic missing-lock case still has a proposal; it must not
be treated as an artifact. A synthetic weekly maintenance rule explicitly
requesting merge/approval applies on both rule passes. A grouped singleton
uses the `lock-file-maintenance-` group slug in its branch name but loses
its presentation group name. Disabled, monthly, unbounded schedule and
UTC/Tokyo start/stop controls remain distinct. Source manager-scoped age
policy wins over package rules; sync off is null, not a zero-age command,
and sync on with unequal base/manager durations passes their maximum.
Actual package-manager enforcement, package-manager configuration and
network/release availability were not executed. In particular, do not infer
that the raw 7-day ordinary version policy protects a maintenance refresh.

For the two exact full catalogs, a maintenance update has no package name,
dependency name or type, datasource, source URL or current version/value.
The known non-matching rule partition is:

| Catalog | absent-identity selector | other literal manager | distinct `isLockfileUpdate = true` | unresolved | matched (first, second) |
|---|---:|---:|---:|---:|---|
| ESLint 793 | 788 | 4 | 1 | 0 | 0,0 |
| Pi 796 | 789 | 6 | 1 | 0 | 0,0 |

`lockFileMaintenance` is not a per-dependency lockfile update. A future
narrow native projection should reuse the same `ReviewBasis` and exact raw
catalog digest, validate the chosen actual Yarn/pnpm lock graph and trusted
runtime/root quotas, and expose a distinct maintenance branch identity. It
should verify the known non-match partition rather than construct a fake
ordinary dependency or invoke arbitrary matchers. Unknown root/nested
maintenance overrides, branch collisions, manager/workspace ambiguity or
runtime policy must hold. `inside_window` is schedule observation only:
source `update/branch/index.ts` additionally checks existing branch/PR,
dashboard requests and rebase state. None of those external facts can be
inferred from the local proposal. No implicit artifact changes or write
allowance, even when a trusted operator wants an automerge preview.

## Native same-basis finite proposal review

`renovo inspect-best-practices-maintenance-branch` reads a finite reviewed
snapshot from stdin. Its `profile` and `trusted` are the same `ReviewBasis`
and exact raw/canonical catalog bytes, manifest, lock and trusted runtime
shape as `inspect-best-practices-composite`. Its `observed` has only the
same basis, `origin` and explicit Unix `now`; it must **not** contain an
ordinary dependency release catalog or fabricated declaration. The two
reviewed original config/lock families are kept (`yarn.lock` for ESLint,
`pnpm-lock.yaml` for Pi); current lock graph validity and single-root
inventory are checked. Unknown rule applicability, drift, workspace or
other lock family fails rather than inventing a proposal. The proposal
identity includes exact profile/clock/trusted fingerprints and the distinct
maintenance branch identity. It is not interchangeable with an ordinary
branch identifier.

`finite_maintenance_policy_complete` is limited to the exact source
proposal, known non-match partition, branch defaults and schedule
observation, not an actual lock refresh. `source_proposal` stays true at
out-of-window instants, and the source auto-merge flag stays distinct from
the trusted merge preview. `post_update_options` is a raw source intent and
explicit trusted intersection, never a verified or executable maintenance
worker. The old lock graph is independently checked, not a proposed new
lock. The synchronized age field is optional, not an implicit zero; both
original profiles leave actual manager age enforcement unobserved. Full
config/repository plan, registry, artifact, and execution flags remain
false; ordinary branch collision and existing branch state remain
unobserved. A source-only proposal with no lock is still covered by the
older independent inventory oracle but outside this verified graph-bound
native review.

Run the native differential oracle after building the exact candidate:

```sh
python3 -B scripts/maintenance_branch_native_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --binary target/debug/renovo
```

This compares both original raw profiles at the 11 fixed instants,
including out-of-window proposals, same-basis rule partition/flags,
old-lock/runtime identity, no dependency/target fabrication, quota and
age/worker intent. Trusted-denial and malformed/tampered/cross-profile
negative controls must also pass. The `condition.rs` extracted source
contains only known non-match partition precedence and optional u64
manager-age max (no security updates or manager enforcement); separate
formal validation is not claimed until the proof lane executes it.

Final combined exact production verification (C major `8cc6374f…` + source
`145fe2c3…` + this independent maintenance candidate, verified combined
source commit `0f5b59846caa1fefb527c1b700c66920e0a9248ca008fb54dd562eab3cd3696e`):
fresh Ohm package-only clean and build, Nextest **596 passed**, 13 existing
environment skips; targeted library/bin/tests all-feature Clippy
`-D warnings` passed. Exact debug binary SHA-256
`0ae0daaa63cde98f7672a50947a432b69fa79fad1e1f7a81e3ae6bfbef790373`.
Ohm per-package dep-info confirms the combined worktree and new production
source. On that binary original maintenance source/native 22 schedule
checks, 2 trusted-policy controls and 22 negative controls passed with
zero differences. Both profile lock graphs are verified (old locks only).
Existing patch 10/14/28 negative, non-major 10/16/10 with 20 separate major
rows, major 10/16 members/16 branches and separate 32/24 with 6 negatives,
and raw pin/replace 29 stage comparisons/53 candidates/20 negatives all
pass unchanged. Pure production `maintenance_branch/condition.rs` SHA
`688bb1f6175117acceff81b9c72c134199d154a59441cab8f3eb3df445a9f67f` and
standalone test passed. This is not a new Kani/Verus result until the
independent proof lane supplies actual solver evidence.
