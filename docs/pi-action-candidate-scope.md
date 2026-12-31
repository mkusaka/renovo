# Original Pi Actions: finite source lookup and branch membership

Status: fixed-source comparison plus native bounded, read-only finite
action candidate & branch-stage review; no digest write. Reference Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
The public Pi original configuration and CI workflow are content-hash
checked. The resolved ordered 796-rule catalog SHA-256 is
`100a31d17da03eedd653785bb89e504c3b02375c1358403d0ff0415aa292e0f9`.
The three exact annotated SHA/tag identities from the original workflow are
read by the real source manager. All subsequent releases, dates and new
SHA values are explicitly synthetic in-memory claims. The real source
`lookupUpdates`, effective rule checks, `flattenUpdates` and
`branchifyUpgrades` run. No GitHub or registry lookup, dependency or
workflow command, artifact edit, SCM operation or commit availability proof
is performed.

```sh
python3 -B scripts/pi_action_candidate_scope_oracle.py RENOVATE_ROOT PUBLIC_CORPUS
```

`--show-rows` includes all source intermediate results and synthetic release
claims. The existing `public_pi_digest.py` independently checks the
projected native raw digest age policy at twelve boundaries; it still
requires full original raw policy rejection by that narrower endpoint.
This source comparison instead exercises complete original-policy lookup
and branch grouping with the real pinned action declarations. The actual
original CI workflow has zero matches for its configured custom regex
manager; a separate synthetic annotation with `lookupName=tool-package`
preserves `depName=tool`, package identity `tool-package`, npm datasource
and versioning, and value `1.2.3`. Preset-expanded custom managers do not
mean the original local manager count changed.

| Original action | Actual annotated tag | Actual digest |
|---|---|---|
| `actions/checkout` | `v7.0.1` | `3d3c42e5aac5ba805825da76410c181273ba90b1` |
| `pnpm/action-setup` | `v6.0.10` | `0977fd99725f1db4007ccb2928dbb4e90d06cc86` |
| `actions/setup-node` | `v7.0.0` | `820762786026740c76f36085b0efc47a31fe5020` |

Eleven finite source scenarios use 33 mocked tag responses, zero unbound
separate digest lookups, 63 lookup/flattened proposals, and 45 members
in 28 rendered source branches. The full original policy gives all checked
patch/minor/major/digest candidates 606,600 seconds (7 days + 30 minutes),
source automerge requested, platform automerge false, PR mode. Nonmajor
and digest proposals enter `renovate/github-actions-non-major-updates`;
major proposals use separately rendered per-action major branches.

| Synthetic scenario | Lookup / flattened candidates | Branch members |
| --- | ---: | --- |
| current tag/digest unchanged | 0 | none |
| digest missing timestamp | 3 | one pending group, 3 digest |
| digest one second before age | 3 | one pending group, 3 digest |
| digest exact age | 3 | one ready group, 3 digest |
| digest one second after age | 3 | one ready group, 3 digest |
| eligible patch and major | 6 | 3 grouped patch + 3 major singletons |
| eligible patch, pending minor, moved digest | 9 | 3 grouped patch + 3 major singletons |
| eligible minor, pending major, moved digest | 9 | 3 grouped minor + 3 pending major singletons |
| mixed per-action age | 9 | 2 grouped minor + 3 separate major singletons |
| all nonmajor ordinary pending, eligible digest | 9 | 3 pending grouped minor + 3 major singletons |
| only one ordinary group member ready, eligible digests | 9 | 1 ready minor (display group absent, slug kept) + 3 major singletons |

The important boundary is **lookup proposals are not final branch members**.
With both an ordinary nonmajor update and a same-tag digest refresh,
`flattenUpdates` preserves both; source branch generation prefers the
ordinary update for the same action. The digest refresh is not a second
simultaneous member. In the mixed age control the `pnpm/action-setup` minor
proposal is pending while its digest proposal passes age. The group still
selects the ordinary member first, then removes the pending member because
other members are ready. It does **not** fall back to the eligible digest.
The two remaining group members are `actions/checkout` and
`actions/setup-node`, and the independent pnpm major branch remains.
When all three ordinary nonmajor proposals are pending and all three
digests are eligible, source still keeps the three pending ordinary
proposals as a pending group; there is no digest fallback. When only one
ordinary group member is ready, source keeps its group-derived branch and
slug but removes the singleton display-group label. The pending newer minor
labels remain reported on the eligible patch lookup (one per action in
the pending-minor control). Conversely, a group where every digest member
is pending is retained as pending, not presented as an eligible group. Major pending singletons
remain visible independently of a ready nonmajor group.

A native bounded review should bind precisely the original workflow bytes,
raw config/rules and current tag/digest occurrences, each synthetic or
independently reviewed target tag/digest and publication timestamp. Keep
lookup selection, ordinary/digest branch priority, pending member filtering
and final branch identity separate. Never choose a digest refresh merely
because its ordinary proposal lost a later group eligibility filter. The
existing digest review and pure ordinary npm composite do not establish
this full original workflow scope. Any supported branch report is
read-only and finite, and cannot infer actual target SHA existence or
approval, artifact integrity or provider dispatch from synthetic data.

## Verified native finite action-stage candidate

`renovo inspect-best-practices-action-stage` is a separate read-only bounded
review of the exact original Pi profile. The request uses the same
`ReviewBasis`, original config/ordered full catalog/old manifest+lock
bytes and trusted policy as the ordinary composite. The `workflow` object
binds the same basis, `.github/workflows/ci.yml`, exact bytes and SHA-256
`84ca36f25785dc4fc9ee430097131ff93855a7dbf728aa0e06ec04fcda376ddf`.
The same workflow hash is required in the observed and trusted objects,
separately from the manifest/lock hash. The existing workflow literal and
digest annotation readers validate the three old exact source references;
no digest approval, grant or patch helper is called. The old npm root lock
graph remains checked as a shared review basis but no lock artifacts follow.

Each observed action binds its old exact full v-prefixed tag and 40-hex
current digest to the extracted workflow identity, explicit repository
source and supplied finite tag/digest/timestamp claims. Duplicate tags,
unknown/malformed identities and conflicting source or workflow references
fail rather than fabricate releases. The same-tag observed digest may
differ from the extracted actual pin (that is the point of a digest
refresh). Observed timestamps refer to supplied full tag releases, not
commit dates, and input hashes and literal SHA shape are not proof of
actual remote commit availability or provenance.

The source-matched full candidate policy/age/merge checks are evaluated
independently for each `patch`, `minor`, `major`, and `digest` kind. Native
lookup retains the highest eligible stable full-version candidate per
ordinary bucket or its latest pending fallback, preserving higher
pending alternatives separately. A changed same-tag digest is an
independent lookup proposal. Group review first chooses an ordinary
nonmajor proposal over the same-action digest, then filters pending
selected members if any selected members are ready. No post-filter digest
fallback is allowed. An all-pending group or independent major singleton
remains visibly pending. A group with a single final member still uses its
verified branch and group slug, but no display group name. Group and report
fingerprints bind exact workflow/clock/trusted evidence and selected
membership. Partial current/source observations hold finite branch
completeness and withhold trusted merge previews, never silently omit a
member as a complete group. A pending branch also withholds its trusted
merge preview; source requested automerge flags remain visible.

```sh
python3 -B scripts/pi_action_stage_native_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --binary target/debug/renovo
```

The oracle compares the 11 exact-source synthetic scenarios, all 63 lookup
and flattened candidates, 28 source branches/45 final source members, the
ordinary-before-digest and post-selection pending behavior, trusted denial
and 19 negative/partial controls. A successful finite scope is not full
config support, repository plan, actual target availability, artifact
completion or execution authority. The original custom regex and other
workflow inventory remain outside this bounded native action scope. The
pure production `composite/action_stage/condition.rs` SHA-256 is
`683ed93f09d493f714e84a624a1bf14c114a594baec181451c458a1490b10472`;
standalone concrete test passed, separate formal proof results pending.

Verified in a freshly cleaned C-only Ohm package target against the fixed
source rows: **599/599** selected Nextest tests (+13 environment skips),
Clippy `-D warnings` across the targeted library, binary and integration
tests, and **0 differences** across 11 source scenarios / 63 lookup
proposals / 28 source branches / 45 final source members / one trusted
policy downgrade / 19 negative or partial controls. The 40-hex target
shape remains an observation, not availability. Replayed the existing
fixed ordinary patch, mixed nonmajor, independent-major/separate-buckets,
29 raw pin stages, maintenance (22 schedules + 2 trust + 22 negative),
and replacement (20 actual current + 9 source scopes + 10 native literal +
22 negative) oracles using the same native binary, all exact/zero source
differences. The C-only debug CLI SHA-256 is
`25b7c03b58aff8e388c20cb57401784770f2a8a8a79011873983e75313565657`.
