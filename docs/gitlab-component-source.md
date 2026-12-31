# GitLab CI component partial-semver source boundary

This is an independent **source-only** witness. It does not run the GitLab API,
execute a component, or create a branch/PR. It does not expand the native
provider/versioning contract. It fixes Renovate
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3, and the existing
reference archive verification (`groups_oracle.verify` checks each non-test
TypeScript source against the pinned archive). All responses are inert
synthetic tags at `gitlab.example.invalid`. No credentials or real registry
data are involved.

## Actual source paths and observed outcomes

| Node source path | SHA-256 |
|---|---|
| lib/modules/manager/gitlabci/extract.ts | d5c9c01f20dc10cc1efc05353c5f946ee8f080752328817c2dcf93feccc2a582 |
| lib/modules/versioning/semver-partial/index.ts | f8c18e695ecb6d1695247a663e0203f3d44f66bf3c303c30a6bd5a55843aa117 |
| lib/modules/datasource/gitlab-tags/index.ts | 0ac304640bf92df1f7c7f3a606a1f15975aa30ccb49b69e2df50895b5bb25188 |
| lib/modules/datasource/git-host-tags.ts | 1b39240a008847c416a6223b0b39bade333fea51e957df1b5d844b4d75e4487e |

`scripts/gitlab_component_source_oracle.py` invokes actual pinned datasource
schema parsing, manager extraction, name normalization, lookup,
range strategy resolution and in-memory replacement, plus the actual
partial-version API. The datasource HTTP method is replaced with an exact
synthetic response, rejecting any unbound endpoint. Both bare registry origin
and `/api/v4` alias normalize to the same registry/cache key and URL-encoded
project route with pagination requested. Nine exact tag name/digest/time rows
are returned; non-semver labels remain in the datasource response and are
filtered by source versioning rather than silently removed at transport.
No digest lookup calls occur in the selected ordinary/pin scenarios.

Actual fixed 25 source profiles, 24 extracted rows, 18 lookup invocations
(17 mocked source calls, one invalid value before source), 26 source proposals
with in-memory replacement and 18 independent version controls. The canonical
fixture is `fixtures/gitlab-component-source.reference.json`, SHA-256
`d2a64a0e154f66e309bad01fdeedce78945882fd568bb549320b2c26bceacd39`.
Mutation tests reject route, digest, preview precision, pin/ordinary priority,
alias, skip and stable/pending range alterations.

* `v1` resolves current highest satisfying stable raw label and preserves a
  one-component declaration on upgrade (`v2`); `v1.2` proposes `v1.3` and
  `v2.1`. No `v` prefix is added to plain partial declarations.
* Partial pin emits exact current label, plus separate ordinary precision-
  preserving proposals; pin strategy does not turn subsequent ordinary
  proposals into exact values. Noncanonical labels and source coercion
  (`release-1.2`, whitespace, leading zero distinction) are separate controls.
* Exact version values need not be present in the source tag list to be the
  source raw current; missing partial range is an explicit invalid-value
  skip. `main` is invalid before any source call. Prerelease only permits
  exact or explicit latest semantics in these controls, not ordinary partial
  ranges. `~latest` replace is no-op, while pin emits selected raw full label,
  including prerelease under the explicit finite control.
* Manager package identity is project `team/project`, not component name.
  Registry alias preserves original manifest host expression in preview.
  SHA without comment is an explicit unversioned-reference skip; a comment
  provides current version metadata, but neither is an ordinary version
  update witness. A flow-style entry has no replacement template and source
  marks digest pinning unsupported. Duplicate project identity with two
  component names is an inventory boundary, not a one-component edit proof.

## Remaining compatibility boundary

A future typed read-only native stage can support canonical exact stable,
major/major.minor and explicit latest versions with independently supplied
ordered complete tag catalog, exact owner/registry/component identity,
raw current versus selected target/value separation, branch type and exact
in-memory literal preview. Coercion, prerelease, ambiguous duplicate
semantics, aliases/flow/digest, noncanonical authority and unsupported
strategy should remain explicit holds unless independently supported.
A supplied snapshot does not authenticate GitLab, component contents,
archive provenance, CI behavior or runtime. No generic write/apply, network,
credential, worker, remote SCM or artifact authority is granted.

## Independent native candidate (unbuilt)

A separate `inspect-gitlab-component` draft implements only the literal
single-root finite scope above, with canonical explicit HTTPS no-port
authority, complete supplied tag records, pinned response/files/trusted
identities, known stable exact/partial/latest and narrow prerelease
controls, source current versus selected raw tag and edit value,
independent exact source timestamp/age and no digest activation.
The strict exact manifest projection allows one block component and
bounded simple inputs; aliases, flow, comments, SHA, coercion, extra
owners, unsupported tags, duplicated precedence and ambiguous exact
current raw spellings hold. All proposals are read-only. Source-only
format/static checks and prepared actual comparison are not native
verification; official Nextest/Clippy and actual comparison still
required.

## Actual completed native gate (2026-12-31)

This supersedes the preceding unverified status for the bounded slice.
Exact source commit `da86fa4cb3da0221812eba60660d8ee11e2930b5fb4c9334a0bb5e22351ad33e`,
module SHA-256
`b51a4598d907bb95b344efc60eff9685dde9c78cca60203b2fa9427d2d15c58e`.
Fresh independent official Rust1.101.0 locked/offline Nextest selected
library and six integration binaries: **618/618, 13 documented skips**,
8.871s tests and 1m37s compile. Targeted all-feature Clippy
`-D warnings` passed (58.70s); fmt and exact dep-info source inclusion
verified. Immutable executable SHA-256
`2b3f7d190dfcec35b0a5b5bd47064c3402e1cb8523568b86d422207f1660b55a`.
An initial invalid test selector performed no compilation; the correct
existing `gitlab_include` target participated in the actual gate.

Actual independent pinned source/native comparison exited0: 25 source
profiles and 26 source proposals, **15 admitted native profiles and 22
byte-exact in-memory proposals**, 10 deliberate source structure/value
scope holds, 34 negative transport/identity/owner/label/metadata controls
and three freshness/age controls. Alias, branch-name/coerced or digest
reference, flow, foreign registry, malformed and duplicate components
remain held rather than claiming generalized extraction or editing.
The exact source row digest confirms the supplied catalog bytes only;
it does not verify actual GitLab, the component runtime or publication.
No live registry, SCM, CI or actual file mutation is performed.
