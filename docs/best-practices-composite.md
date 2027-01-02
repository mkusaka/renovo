# Composite read-only best-practices review

`inspect-best-practices-composite` accepts a JSON review on stdin. The
first slice binds the two exact original public JSON5 policy bytes to
all **793** or **796** fixed upstream resolved rules, a fixed recommended
monorepo grouping catalog, the original root `package.json`, and a
complete verified Yarn classic or PNPM v9-format direct graph. Reference
revision: `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.

The output is an **ordinary direct npm stable patch review over a finite
supplied release catalog**, not a full repository plan. A source matcher
without a source observation remains conditional. Entire fixed rule arrays
are searched in order, including unsupported selectors and effects; a
known false conjunct can rule out a candidate, but no unknown is silently
false. Applicable unsupported candidate effects, unknown candidate-affecting
rules or disagreement with the independently implemented range/age/group
components hold that candidate. Presentation-only unknowns and separately
implemented operation effects remain visible. No full preset claim arises
from only one known effect.

The same `ReviewBasis` (base, raw config/manifest/lock/rules/group-catalog
SHA-256 and exact lock path) must appear in the profile, observations and
trusted policy. Every ordinary direct declaration must have its exact
verified current version and current release in the finite list. A range
floor is not a substitute for an installed version. A supplied lower
satisfying release that could change upstream's raw current resolution
holds the row. The release list is sorted and duplicate/foreign identities
are rejected. `{status:"observed",url:null}` explicitly differs from
`{status:"unobserved"}`. Source context and publication time belong to the
reviewed candidate key; the source digest and state, not raw metadata,
are emitted. Whole observation and trusted policy hashes bind group identity
and are invariant to harmless array order.

Request shape:

```text
{
  schema: 1,
  profile: {
    basis: {base,config_sha256,manifest_sha256,lock_path,lock_sha256,
            rules_sha256,recommended_groups_sha256},
    config, manifest, lock, rules, recommended_groups
  },
  observed: {
    basis, origin: "synthetic_finite" | "reviewed_finite", now,
    declarations: [{dep_type,dep_name,current_version,
                    source:{status:"observed",url:"https://..."},
                    releases:[{version,published}]}]
  },
  trusted: {
    basis, automerge, runtime: "yarn_classic" | "pnpm", runtime_version,
    allowed_options, dashboard, approval_required,
    concurrent_limit, hourly_limit, open_prs, created_this_hour
  }
}
```

All hashes cover exact UTF-8 bytes. The recommended group-catalog bytes
are pinned separately (`aa7239faca42a3d2a33a9c955f5a71e8f3258d50c7e6501563cac05412a97282`),
then independently checked through the existing canonical grouping projection.
`rules` is the pinned canonically
key-sorted JSON rule array (array order preserved). `published` is an
explicit whole UTC epoch second or null; `now` is a supplied trusted
whole second. `open_prs` and `created_this_hour` are independent finite
usage observations or explicit null. Caller-provided base, source and
catalog observations are bound but not authenticated by this CLI.

Only exact ordinary manifest updates or reviewed caret/tilde `bump`
results are selected. Stable advancing patch targets at or older than
required age+buffer are eligible, the highest eligible target is used,
and missing/young publication times remain pending. Nonpatch candidates,
unsupported range workflows or missing/contradictory current/lock/source
observations cannot claim complete membership. Peer, optional, engine,
packageManager, other managers, workspace, alias, replacements, Node staged
pin, digest, lock-only, maintenance and the whole lookup workflow are
outside this specific slice. They retain separate tests and holds.

The internally selected group and its member current/target IDs, raw
profile and exact lock are the inputs to the existing reviewed group,
commit-body and post-update projections. The same members' raw merge flags
are folded through the existing proven group condition with the separately
supplied trusted policy; no independent caller-supplied desired group can
be swapped in. A partial scope, singleton (actual branch rendering not
reviewed), or unknown operational effects withholds complete merge preview.
Known-member presentation previews are explicitly not proof of actual branch
membership. Root quota uses the intersection of repository and trusted
limits; dashboard display and independent approval restrictions cannot
be manufactured by a repository config. The current post-update worker
option results remain held, even if independently allowed.

`finite_ordinary_patch_scope_complete` is about only this caller-provided
finite slice. `full_config_supported`, `full_repository_plan`,
`registry_availability_verified`, `artifact_complete`, `branch_identity_complete`
and `executable` are false; no adapter, worker, external request or write
exists in this command. Group preview is not a merge approval or evidence
of a real provider's current state. Source metadata used in the fixed
reference is exact **current version** public metadata, reused only as
an explicit synthetic future-candidate source context.

The source oracle installs no package and makes no external request. It
uses pinned source manager extraction on the exact staged public root
manifest and locks, finite synthetic patch timestamps, actual rule
resolution, current resolution, filtering/bucketing/internal checks,
range generation and branchify, then compares the native composition.
It includes age at the boundary, higher eligible, missing higher timestamp,
all pending and a singleton under both original profiles. An additional
actual source-matcher pass distinguishes 462 potentially applicable
source selectors per original profile from explicit absent-source
nonmatches; the unknown-source native projection must retain them.
The raw current
metadata fixture stays in its dedicated `fixtures/best-practices-audit/`
folder and must not be mixed with the shadow corpus.

## Verification evidence

2026-12-31 UTC, Ohm 1.100.0-18: targeted `--locked --all-features`
nextest across the library and best-practices/current-age/Node/dep-types
integration suites **562/562** passed (13 existing environment skips).
Pinned actual reference/native CLI comparison: 2 raw public profiles,
10 finite catalog scenarios, 14 selected patch members; zero differences
in selected candidates, effective release-age, group assignment, source
rule matching/conditional coverage, same-member merge flags, tables or
post-update option sets. Both profiles' unknown source contexts retain
462 potentially applicable source selector rules; explicit absence vetoes
these under the actual source matcher. 28 native negative/hold controls
cover stale/mismatched basis, rule and recommended catalog tampering,
wrong installed current, duplicates, foreign identity, missing timestamp
field, runtime mismatch, absent versus unobserved source, omitted catalog,
and quota/known usage. Observation permutation preserves output and
changing independent trusted policy changes the group review fingerprint.
Source-driver basis/metadata tamper unit tests 2/2 passed.

Clippy with `-D warnings` passed the same Rust targets. The final native
source differs from the tested binary only by Clippy's equivalent
JavaScript-safe integer bound spelling (`<= 2^53 - 1` to `< 2^53`);
final integrated binary and official stable verification remain separate.
No live endpoint, worker, package-manager command, artifact, branch or PR
write was used by this read-only composite. Pure production source hashes
for follow-up proof:

- `composite/condition.rs` release age:
  `05272afde0ad4a0dd1a498200ae0c94cf0443050ebdf56c4551acbac5e54609c`
- `composite/intent/condition.rs` finite member scope and operation gate:
  `d3f94949b5a440ee4032ef98930d80f3cd33a6c1a37d70e5e1f7427769e12830`

These gate properties are not yet new standalone Kani/Verus results;
the existing merge fold is reused without modifying its proven source.

## Optional non-major bucket scope

The default `scope` is `ordinary_patch` (original behavior). Set
`scope: "ordinary_non_major"` explicitly to review the pinned source's
shared stable patch+minor bucket over the same finite ordinary direct
catalogs. The pinned full rule arrays have zero bucket-separation rule
overrides, both original raw profiles use `separateMajorMinor=true`,
`separateMinorPatch=false`, and no separate multiple minor/major buckets.
The native scope checks these restrictions before admission. It chooses
one highest age-eligible member target across patch **and** minor rather
than emitting separate updates for the same direct declaration. An
independent major candidate is reported with its rule coverage and its
`major` bucket, held outside this scope, and never selected into non-major
membership. This is not a major proposal or a claim of all branch identity.
The original default patch mode still holds any nonpatch advancing release.

`scope`, `finite_scope_complete`, and
`finite_ordinary_non_major_scope_complete` distinguish the explicit new
scope; the old patch-completeness flag is true only in patch mode. The
non-major group fingerprint includes its explicit scope, while the
original patch-only identity format is preserved. Even when exact group
member values coincide, a different reviewed scope cannot reuse an
identity. The complete same-member commit/table, merge and option gates
remain unchanged; any incomplete candidate or operational evidence holds
those previews under their original rules.

Source-only evidence on the two original public profiles (`f9ee0f0…`):
10 new mixed catalog scenarios include eligible patch with pending minor,
eligible minor superseding patch, one patch and one minor in the same
group, independent major pending, and all non-major pending with major
eligible. Actual source `groupReleasesIntoBuckets`,
`filterInternalChecks`, and `branchifyUpgrades` selected 16 non-major
members and 16 independent major members. The complete major branches
never joined the non-major group. Targets/times are finite synthetic
controls; native major artifact or branch execution remains outside.

Native combined verification **passed** on 2026-12-31 UTC (Ohm
1.100.0-18): 584/584 targeted tests across library, best-practices,
current-age, Node, dep-types and migration suites (13 existing environment
skips), same targets Clippy `-D warnings`. Final executable comparisons:
original patch scope 2×5 profiles, 14 selected members, 28 negative
controls, unchanged source coverage and 462 unknown-source possible rule
IDs per profile; mixed scope 2×5, 16 selected non-major members, 20 major
candidate rows explicitly outside, 10 negative controls; **zero** source
policy/group differences. The comparison included a mixed patch+minor
group, higher minor pending versus eligible patch, independent major
pending, and no non-major candidate while major candidates remain outside.
The compatible old default scope still holds mixed nonpatch rows, and
identical selected values under different scopes obtain different group
review fingerprints. The same tested executable also contained the
independently committed raw caret stage; its own 29 actual source lookup
and 53 candidate comparisons have separate evidence. No adapter or write
was used.

The standalone pure production bucket classification/stable numeric
maximum (`composite/bucket.rs`) SHA-256 is
`fb71417ff4c50a484470aebbc0ea4d0baf998ba0f59d908bd06e5a656a41f925`;
formal proof tracking is separate from these actual-source tests.

## Optional branch-scoped ordinary major and separate buckets

`scope: "ordinary_major"` reviews the independent ordinary major bucket;
`scope: "ordinary_separate_buckets"` reviews the major and shared
patch/minor buckets separately. The source-default bucket and branch
rendering constraints are validated from the exact two pinned profiles and
full rules. A declaration can now have two separately selected winners in
separate-bucket scope, never a single max across both. The original patch
and non-major modes keep their previous membership and fingerprint formats.
The raw pin/replace stage still has its separate manifest/release identity
and is not converted into an executable ordinary group.

In these explicit scopes, the bounded branch identity is distinct from
candidate group labels and final presentation. Standalone canonical ASCII
npm names use the actual source default `renovate/<dep-sanitized>-<major>.x`.
A named group uses `renovate/<slug>` for non-major or
`renovate/major-<slug>` for major. Group names and slugs must be in the
existing reviewed literal ASCII subset; more general sanitization,
templates and punctuation are held rather than guessed. The source's
singleton lazy-group behavior still uses the group-derived branch name,
but the final display `groupName` is absent. A finite reviewed singleton
branch can therefore be complete for this bounded identity, unlike an
unexamined singleton in the older display-group scope.

`branch_review` retains its bucket, rendered name, candidate group label,
source group slug, final display group label, first member in the actual
source ordering, and reviewed raw branch constraints (`minimumGroupSize=1`,
no raw dashboard/PR approval requirement under these two source profiles).
Source first-member merge mode and all-member automerge are reported
separately from the existing trusted all-member merge fold. A repository
flag cannot establish trusted authorization. Incomplete membership,
ambiguous group labels, ungrouped sanitization collision or a branch-name
collision across buckets holds branch identity and operation previews;
no cross-bucket membership is combined. Source `branchify` can actually
merge pathological collisions, so this is an explicit conservative hold,
not an assertion of exact rendering for those unsupported cases. An
ungrouped types-pair collision remains held; named paired-types table
ordering beyond the existing reviewed order is also held.

`finite_ordinary_major_scope_complete` and
`finite_separate_buckets_scope_complete` distinguish the new scope. A
`branch_review.finite_branch_identity_complete` is only an exact reviewed
branch name/member set within the finite supplied eligible candidates and
fixed defaults. Full repository plan, full branch identity, whole config,
registry availability, artifact and execution authority remain false.

Source-only evidence for the exact original two raw profiles: 20 major
candidate rows, 16 age-eligible selected major members in 16 independent
branches. ESLint `renovate/compare-versions-4.x` and `renovate/tslib-3.x`;
Pi `renovate/oxfmt-1.x` and `renovate/major-oxlint-monorepo`. Oxlint's
flattened candidate group label is `oxlint monorepo`, the rendered slug
is `major-oxlint-monorepo`, and the final singleton display group label is
absent. Mixed separate-bucket source controls retain 16 non-major members
in 8 non-major branches without altering the 16 major members. First
member, raw merge flags, source constraints and table/post-update options
were captured from actual source `flattenUpdates` and `branchifyUpgrades`.

Ten additional pinned-source template controls preserve same-name major
versus non-major branch prefix separation and first-member/approval
ordering, singleton group deletion, types pair ordering, sanitization
collision, different labels sharing slug, cross-bucket slug collision,
minimum-group-size difference. Three are under exact raw ESLint policy
with a synthetic manifest: named major `oxlint monorepo` with two members
ordered `@oxlint/plugins` before `oxlint`, ungrouped sanitizer collision
`@scope/foo`/`scope-foo`, and a dotted package name. Synthetic collision
and punctuation are conservative native hold controls, not full source
rendering claims.

Final native validation at the exact scope candidate: fresh Ohm package
outputs rebuilt after cleaning only C's private Renovo package cache;
Clippy targeted all features and tests `-D warnings` passed. Nextest
588 passed, 13 pre-existing environment-skipped. Final debug executable
SHA-256 `c78fe828508787ec3f9dc768b24c9e5d590706a945528329b3e9abb21b226e96`.
Per-package Ohm dep-info references this exact worktree and the new branch
scope production file. On this same executable, fixed-source actual major
scope 10 scenarios/16 members/16 branches and independent combined scope
32 members/24 branches agree with source. Native synthetic named group has
2 members; 6 negative controls include 2 explicit collision/punctuation
holds. Source-native differences 0 in the supported scope. Existing patch
10 scenarios/14 members/28 negative, non-major 10/16/10 with 20 independent
major rows, and raw pin/replace 29 actual source stage/53 candidate checks/20
negative also agree. No proof result or provider, lock refresh, worker,
complete configuration or availability validation is inferred from these.

Pure production branch-membership gate for the independent proof lane:
`composite/branch_scope/gate.rs` SHA-256
`f7473a2201a95486ff718a7bd56c94fb60b1e80bc0c308d8a5ba68aa25bc43cf`.
The prior bucket-selection pure source hash remains unchanged. The new
internal enum names preserve all previous serialized `ordinary_*` scope
names and the existing patch-only group fingerprint format.

## Ordinary Rust regression: finite catalogs on the original roots

The integration suite exercises `inspect-best-practices-composite` using
the existing [original profiles](../tests/support/original_complete_tree_cases.json)
and [locked inventory and source URLs](../tests/support/original_joint_source_cases.json).
The higher versions and publication times are synthetic, from the five
patch and five mixed cases defined in the [source oracle](../scripts/best_practices_composite_oracle.py).
These tests do not run the source worker, verify the live registry,
generate lockfiles or authorize operations.

Each row combines five scenarios per root (ten calls per row, 40 overall):

| Scope | Advancing candidates | Selected members | Groups |
| --- | ---: | ---: | ---: |
| Patch (default) | 40 | 14 | 8 |
| Shared non-major | 60 | 16 | 8 |
| Major | 60 | 16 | 16 |
| Separate buckets | 60 | 32 | 24 |

Each inspection also checks all 14 ESLint or five Pi ordinary locked
declarations, including Pi ranges whose floors differ from the lock.
Cases distinguish the age boundary, missing release times, one pending
member, and independent major/non-major winners. They check candidate
identity, ordered members, next values, branch slugs and display labels,
commit table cells, options and merge intent. The patch singleton remains
incomplete; the major oxlint singleton retains its branch slug but no
display label. No review grants execution authority.

```sh
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features --test original_composite --no-fail-fast --test-threads 2
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

Test-only revision `a7f5703b5f079cbe66ef8b168bcb9a4343bd2bd2d4d6da4aaa76a4150f1a05e8`
shares production tree `6fcc73b2cf080918a47265c1f46da35e0277c6fabf0edd2e7deb628d1b3b2df1`
with `701b64646c94eff74b2f551629717be70f5088358e6622c297ddf7206663c162`.
2027-01-01T23:59:43Z to 2027-01-02T00:06:32Z on rustc 1.101.0 (4fe83d837 2026-12-22):
formatting passed, all eight tests passed (zero skipped), strict all-target
Clippy passed. This targeted run does not measure aggregate coverage.

- Input hash list SHA-256: `06fbe022dbbbf6aff96182a769b21d6618f7db01021e60ded5979360e6b966fc`.
- Nextest log SHA-256: `bc5273a9c100b97b5d8b874df7f505e95c13d41d46b9c850714833839d24cf09`.
- Clippy log SHA-256: `da50813c0622afc132a0686d3209cfc415d8ef78acc8409e97195dceef68e3f0`.
