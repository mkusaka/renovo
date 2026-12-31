# Full best-practices applicability evidence and completion boundary

This source-only audit keeps the complete ordered preset rule catalogs
in scope. It does not infer complete native support from individual
read-only inspectors or from a control plan with a weakened policy.

The pinned source actually extracts the two digest-checked public
manifests with the npm manager's lockfile post-extraction and the
captured Pi workflow with the GitHub Actions manager. Custom regex and
JSONata manager file matching/extraction is examined on the exact
captured files. This is not evidence of complete repository file
coverage or actual release availability.

For every observed eligible declaration, the driver records the
pre-lookup rule application and the conditional source-URL and
synthetic update-type contexts. Synthetic targets are increments of
the observed lock version (or exact literal declaration), not
registry candidates. The source matcher list executes in the pinned
order; one matching rule at a time is applied with the pinned
`applyPackageRules` implementation. The resulting entire effective
config is checked against the pinned full rule application at each
stage, including `resolveUpdateTypeConfig`. Matched rule indices,
hash-bound catalog identity, selectors, effects and conditional
metadata requirements remain separate. An unresolved source, release
age or expression is not silently interpreted as false. Removing
only currently unobserved selectors is a conservative conditional
probe at the observed rule state, not a claim of exhaustive
counterfactual matching when earlier unresolved rules change it.

## Fixed observation

| Source policy | Full rules | Actual declarations | Source-unobserved baseline matched / conditional rules | Exact current source observations | Exact current source-context matched / conditional rules | Combined synthetic update variants |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| ESLint | 793 | 17 | 10 / 464 | 14 | 11 / 1 | 84 |
| Pi | 796 | 13 | 15 / 464 | 6 | 10 / 1 | 60 |

The ESLint 17 declarations include 14 direct locked entries and three
wildcard peers without independent locked versions. Pi has five
locked npm dev declarations, one wildcard peer, an engine range,
one exact pnpm package-manager declaration, three digest-pinned
Actions and two source-extraction skips (unsupported runner and
unspecified action tool version). The original Pi `@types/node`
manifest declares `^26.6.11` but the exact lock version is **26.6.12**;
the pinned pre-lookup policy applies node versioning. The original
pi-coding-agent and TypeScript locks are also distinct from their
manifest minima.

The full resolved policy rule digests, computed by sorting object
keys while preserving array order, are:

- ESLint: `f2fecc2b3601c8bd9bfd5e1f73036742fe2448d4644be8bf5a7abb797c65daa2`.
- Pi: `100a31d17da03eedd653785bb89e504c3b02375c1358403d0ff0415aa292e0f9`.

Both policies retain a conditional union of 464 rules without source
metadata. It is not correct to count those as unmatched. The 20
reviewed official public npm exact-version responses (14 ESLint, 6
Pi) were captured once at 2026-12-31 14:22:50–14:23:03 UTC, all
HTTP 200 with exact package/version identity. The fixed minimized
fixture records URL, observed time, byte count, full original body
SHA-256 and repository/homepage source fields. Raw bodies were
independently digest-checked and preserved in capture scratch; the
repository fixture intentionally does not publish unrelated package
scripts and maintainer metadata. No registry credentials, redirects
or package archives were used. The capture script is explicit and
separately invoked; the reference audit never fetches network data.
A holder of the raw responses can independently recheck their full
digests and exact minimal projection using
`capture_public_npm_current_sources.py RAW_DIRECTORY PROJECTION --verify-only`.

The exact-version data is passed into the pinned npm datasource
`getDependency` and metadata normalization as a one-version
intercepted mock packument. All 20 yielded a source URL. This is an
**exact-current-version** repository observation, not proof of the
actual full packument's package-level/latest repository or the
synthetic candidate's release-specific source. It narrows the
version-scoped source-selector conditional union to one rule in
each repo; the baseline unresolved source union stays intact until
a complete package/candidate metadata observation exists. A GitHub
identity-derived public action URL is likewise a labeled control,
not a fetched source response.

## Native effects that still prevent completion

Even after isolating exact current source metadata, the applicable
rules include the following uncovered compositions.

| Scope | Already verified bounded components (not full composition) | Separately reviewed/held effects | Unmodeled effect keys |
| --- | --- | --- | --- |
| ESLint matched rules | groupName, groupSlug, minimumReleaseAge, rangeStrategy | abandonmentThreshold, internalChecksFilter | prBodyColumns, semanticCommitType |
| Pi matched rules | groupName, minimumReleaseAge, rangeStrategy | abandonmentThreshold, automerge, automergeType, internalChecksFilter, pinDigests, versioning | changelogUrl, commitMessageTopic, prBodyColumns, semanticCommitType |
| Conditional source/expression rules | groupName | — | prBodyDefinitions, semanticCommitType |

A working root/group age projection, fixed replacement catalog or
abandonment metadata report does not implement all effects of a
matching upstream rule. Root-level dashboard/config-migration/lock
maintenance, custom-manager applicability, npm package-manager age,
PR quotas and commit presentation or post-update options still need
the appropriate whole-workflow gate. In particular ESLint's
`yarnDedupeHighest` intent is not native execution. The candidate
probes do not synthesize replacement, pin, lock maintenance, rollback
or other unobserved update kinds. Explicit unprobed selector names,
per-declaration matched rule IDs, conditional metadata counts, actual
source status, candidate target/value controls and component/effect
classifications are in the fixed audit JSON. These are source-side
observations and named bounded native components, not a ranking of
overall compatibility.

## Binding a candidate/group planner without false completeness

The next integrated compatibility gate must use exact base and raw
configuration/catalog, manifest, scope/lock and released metadata
identity rather than trusting an independently reported lower bound.
It must distinguish observed source absence from unavailable source.
Evaluate selectors and effects in original order at the actual
manager, datasource, declaration, current release, candidate release
and update stages; any relevant conditional rule remains a hold
until its inputs and semantics are resolved.

Only when every **candidate/group-affecting** effect is independently
verified and the composition agrees with the pinned source may that
bounded projection feed the ordinary native candidate selection and
group planner. Effects that are truly separate (e.g. reviewed
automerge intent) must remain explicit non-authority boundaries, not
silently omitted; unmodeled effects that can affect plan shape,
release eligibility or naming keep the candidate or group held.
The projected policy must preserve exact group membership and
update type, source and lock identity, version mode, range, release
age and matching order. Actual source/published and lock evidence
are necessary; the synthetic comparisons alone do not satisfy them.
Patch, lock/artifact regeneration, publication and platform
operations retain their own separate approval gates.

Every source audit summary asserts `full_config_supported: false`
and `native_plan_complete: false`. The optional public reference
driver checks the entire fixed summary without any network call.

The standalone applicability and normalized public-source captures live
in `fixtures/best-practices-audit/`. They are not executable snapshot/reference
pairs in the strict installed-preview rollout corpus. The original nine
rollout pairs and their promotion commitment remain unchanged.
