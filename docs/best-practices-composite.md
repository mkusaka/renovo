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
