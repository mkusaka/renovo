# Full fixed original public corpus source candidate/lifecycle scope

Pinned Renovate source `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
The two exact public-corpus snapshots contain 3 ESLint and 4 Pi files. The
actual original root npm and Pi workflow extraction is unified here. This
is **all extraction in those supplied fixture files**, not an inventory
of an unobserved repository tree: the original workflow references
`.node-version`, but that file is not part of the supplied corpus and no
runtime version is inferred. No live registry, archive, runtime, worker,
SCM, PR, artifact or write is involved.

The actual source `fetchUpdates` (including source `lookupUpdates`),
`flattenUpdates` and **one combined `branchifyUpgrades` call** per
scenario run under all 793/796 fixed ordered rules. Each synthetic
scenario has a single fixed UTC clock. The same datasource/package
catalog response (including ordered raw releases, latest tags, observed
stability/deprecation and source URL) is bound by a canonical SHA-256 and
reused by each declaration of that package, notably direct + wildcard
peer siblings. Separate contexts are not fabricated for the same package.
All eligible source datasource methods are mocked locally by exact key;
all original source metadata URLs were independently observed for the
actual package current versions as in the existing fixture. Action digest
claims are explicitly synthetic and bound to finite rows.

## Actual extraction and explicit skip boundary

| Original profile | Direct npm | PM | peer/engine | pinned Actions | extraction skips | total |
|---|---:|---:|---:|---:|---:|---:|
| ESLint | 14 | 0 | 3 | 0 | 0 | 17 |
| Pi | 5 | 1 | 2 | 3 | 2 | 13 |
| **Total** | **19** | **1** | **5** | **3** | **2** | **30** |

The actual Pi `github-runner ubuntu latest` row is skipped during source
extraction for `invalid-version`. The actual `uses-with node`, package
`actions/node-versions`, `github-releases` row has no current value,
`skipReason=unspecified-version`, `skipStage=extract`. Both remain in the
source fetch output with zero updates and **zero datasource queries**.
The exact original custom.regex config matches **zero** entries in the
supplied original workflow. Do not silently omit the skip rows, invent a
Node runtime value, or make the numeric runner scanner start updating
`latest`. No additional source files were asserted to exist or not exist.

Across 5 scenarios/profile, 140 eligible declaration lookups share 120
actual mocked datasource queries (70 ESLint and 50 Pi), with exact key and
response digest binding. The four actual duplicate direct/peer package
identities account for the 20 avoided calls. No unbound Action digest,
runner or unspecified tool input lookup was invoked. The full old
package/lock/workflow/rule byte identities are checked before lookup.

## Actual joint source branch evidence (2026-12-31 UTC)

| Profile | Scenario | Flattened | Final branches | Final members | Manifest-changing branches |
|---|---|---:|---:|---:|---:|
| ESLint | current only | 12 | 3 | 12 | 2 |
| ESLint | all ready | 32 | 15 | 30 | 14 |
| ESLint | mixed ready/pending | 32 | 15 | 25 | 14 |
| ESLint | all pending | 32 | 15 | 30 | 14 |
| ESLint | latest/deprecation | 16 | 4 | 15 | 3 |
| Pi | current only | 4 | 2 | 4 | 1 |
| Pi | all ready | 24 | 13 | 21 | 8 |
| Pi | mixed ready/pending | 25 | 14 | 20 | 9 |
| Pi | all pending | 25 | 14 | 22 | 9 |
| Pi | latest/deprecation | 19 | 8 | 16 | 3 |
| **Total** | 10 | **221** | **103** | **195** | **77** |

Each scenario still independently generates one maintenance proposal.
`current_only` generates the 14 actual caret dev pins even without a
future release: ESLint 11 (including the definitelyTyped branch) and Pi 3.
Exact dev values are not source pin proposals. Source lookup/branch grouping
may remove candidate branch members (pending group members or overlapping
Action digest/ordinary candidates); flattened candidates are **not** final
branch membership. All observed source `isLockfileUpdate` flags are false
in these exact finite scenarios. The actual `updateDependency` helper
applies all selected npm members sequentially to the original manifest
in memory, preserving a branch-specific preview SHA and changed/no-edit
status. This is not lock/artifact generation.

Running each source candidate lane (`ordinary`, `package_manager`,
`peer_engine`, `actions`) in isolation against the **same fetched lookup
results and clock**, then comparing complete branch membership/flags to
the genuine joint source plan, yielded **zero branch differences** after
removing the independently repeated maintenance identity and **zero
cross-lane branch-name collisions** for these ten finite scenarios. That
is measured evidence, not a reason to assume arbitrary future branch names
or groups remain disjoint. Source order and exact final branch/member
identity are retained in the machine-readable `--show-rows` output.

```sh
python3 -B scripts/original_full_lifecycle_scope_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --sources fixtures/best-practices-audit/public-npm-current-sources.reference.json --show-rows
```

Exact source-only result file SHA-256
`f7051c4da2334771c26ae551f85c54bae2e125242aefc43aab9dc5123a1d8e15`
(1,065,763 bytes in the recorded serialization). The source metrics are
now fixed in the comparator; changing a source candidate count, actual
branch identity relation, skipped identity or response binding fails.

## Native composition boundary remains open

A future native full finite review must construct all stage results from
a single `ReviewBasis`, one clock, consistent canonical source-response
key/fingerprint and independently supplied trusted old-runtime policy.
The actual source candidate identity includes manager, file, declaration
section, name, update kind, selected release, proposed literal value and
digest; stage precedence and branch membership must be checked by actual
source semantics. An input cannot assert a trusted/preapproved serialized
stage report. Explicit original source extraction skips are part of the
inventory, while observed-but-invalid current and unknown/unreviewed
metadata have different hold reasons. A combined profile is incomplete
if any applicable source effect/selector, member, raw pin, conflicting
identity or artifact boundary remains unresolved. Cross-lane branch-name
collision is a separate hold; maintenance generation and schedule are
separate. Existing native isolated reviews, raw pin scope and exact source
candidate stage checks are useful evidence but are not yet full joint
native execution or authority. Actual archive/provider/runtime/lock
graph regeneration and worker/SCM operations remain separately unverified.

### Source member precedence and pending pruning follow-up

The follow-up retains actual source flattened branch name, candidate group
name/slug, file replace position, merge flags and minimum group size. It
independently replicates the fixed source member projection against the
actual `branchifyUpgrades` result: branch insertion order is the flattened
first occurrence; preserve the first nonempty new value for identical
`(packageFile, depName, currentValue)` and drop a later differing value;
then, if any member of a branch is ready, remove pending members of that
branch; preserve all members of an all-pending branch. Final ordering
uses the pinned source's dependency/position ordering, singleton display
group removal and first sorted member's platform/type flags, with
source automerge folded across retained members. All original actual
branches conformed, including the independently selected ordinary lane.
This is a finite comparison, not authority to silently collapse arbitrary
name collisions or a policy for other extraction scopes.

Of the **26** flattened candidate members absent from the actual final
branches, the source first-value collision filter explains **19** and the
pending-member filter **7**. Specifically, ESLint has **7 raw pin before
ordinary collisions** on `@types/eslint` and/or `@types/estree` in the
`renovate/definitelytyped` branch and five pending-member removals; Pi
has **12 ordinary Action before digest collisions** and two pending
removals (one npm Node-types member, one Action member). First-value
collision precedes pending filtering, even if the later proposal's age
status differs. A cross-lane branch collision is still a separate hold.

The isolated ordinary npm lane's actual full source subset (maintenance
excluded) is **166 flattened proposals, 68 branches, 153 retained
members**, including exactly seven raw pin/ordinary collisions and six
pending removals. Its five scenario totals per profile are:

| Profile | Scenario | Flattened | Branches | Retained |
|---|---|---:|---:|---:|
| ESLint | current only | 11 | 2 | 11 |
| ESLint | all ready | 31 | 14 | 29 |
| ESLint | mixed | 31 | 14 | 24 |
| ESLint | all pending | 31 | 14 | 29 |
| ESLint | latest/deprecation | 15 | 3 | 14 |
| Pi | current only | 3 | 1 | 3 |
| Pi | all ready | 12 | 6 | 12 |
| Pi | mixed | 12 | 6 | 11 |
| Pi | all pending | 12 | 6 | 12 |
| Pi | latest/deprecation | 8 | 2 | 8 |

Extended actual source evidence file SHA-256
`f1fb343513f9996a0491a48cefd4783e7e0df449999d1ac8e53e07a6d1fe61e6`
(1,213,869 bytes in the recorded serialization before the extra derived
ordinary-lane drop list). The fixed drop counts and ordinary subset
metrics were checked on that same completed actual source replay. This
proves neither the native combined planner nor an actionable pin merge;
the source pin release-age exemption is accompanied by a manual age
validation note and is not independent authorization.

An additional independent in-memory byte expectation has also been
checked against the actual source preview hashes of **all 68 ordinary
branches** (47 ESLint, 21 Pi), all changing the original manifest. For
these fixed exact source files, each retained member's JSON package key
and old literal matched once; replacing only that literal with the
source's new value reproduced the actual source bytes, and parsing each
intermediate result verified exactly its original dependency section/key
changed. Raw caret removal for pin and source floor values, as well as
pending-only branch previews, were included. This is finite source
artifact-preview evidence, not a native editor or authorization; the
existing generic version-preserving editor must not silently turn a raw
pin into a caret-preserving edit.

### Lookup age and emitted bump policy are distinct source stages

The fixed full actual source probe now retains `source_is_bump` on each
lookup/flattened/final member, and independently calls the actual
`checkMinimumReleaseAge` on the selected ordinary release's pre-generation
lookup configuration. It compares lookup `isPending` to the actual emitted
source update and separately preserves the emitted update-type config's
effective age from the source resolver.

All **12** actual ESLint in-range direct nonmajor bump updates (three root
runtime dependencies across all four advancing finite cases) use **261,000
seconds lookup age** and **0 seconds emitted age**. Four are still pending
at source lookup (one mixed and three all-pending). This is source's
`generateUpdate` `isBump` flag when `rangeStrategy=bump` and the selected
release satisfies the old requirement, followed by the actual update-type
matcher matching primary kind **or** `bump`: pinned rule 790 has
`minimumReleaseAge: null` for bump/lockfileUpdate/rollback at the emitted
stage. It must never retroactively bypass the pre-generation eligibility
gate. The original Pi profile has no such generated bump flag in these
cases. For non-bump ordinary updates both independently measured ages
agree; source pin age exemption remains its own case.

Actual extended source replay succeeded with all ten prior joint/isolated
branch counts, 26 drops, exact 68 ordinary source preview bytes, and new
age/flag assertions unchanged except the newly exposed stage distinction.
Source output SHA-256
`3e3533e1b1914a6da70b269bd16c41a05f0607f1b8c338d38f16b9ddcfe869da`
(1,260,959 bytes in recorded serialization). This is not an age exemption
for general candidate selection or permission to create/update a PR.
