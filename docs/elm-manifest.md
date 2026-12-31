# Reviewed Elm identity and application graph boundary

The fixed Renovate manager `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`
extracts the actual required `elm-version` compiler declaration as
`depName=elm`, `packageName=elm/compiler`, `datasource=github-tags`,
`depType=elm-version`. It also extracts each of four application dependency
roles and the separate flat package dependency/test roles. A missing
compiler field is not a schema-valid Elm manifest. The prior native
synthetic single-declaration fixture omitted that required field; its
replacement is a valid compiler-only application. This deliberate fixture
identity correction requires an independently checked preview baseline
update, not a weakening of the old check.

The native candidate uses the same complete schema role inventory, exact
source spans and actual source package identity, with the existing
source-backed dependency-type index and compiler local alias. It holds
ambiguous duplicate/escaped declarations rather than approximating an
edit. The compiler metadata route is bound to exactly `elm/compiler`
under the normal independently scoped grant. No cross-package grant
inheritance is added. The new narrower explicit/default `elm` comparator
only supports canonical stable exact literals, including that compiler
and actual `elm-package` names. Package ranges remain visible in the
inventory but outside this narrow candidate-selection/manifest-edit mode.

The pinned `updateArtifacts` verifies **every** listed application package
against its published package manifest and compiler compatibility; absence
of a lock file does not make a nonempty application an unreviewed safe
manifest change. `plan` remains read-only, but the ordinary patch/branch,
committed candidate stage and recovery restore hold application writes
with unresolved dependencies, including omitted or fabricated source
snapshots and unreviewed nonempty candidate contents. Empty valid
applications and package-only source shape do not require this application
graph check; ordinary exact provider verification, Git CAS and separately
authorized operational policies still apply. The complete external
published graph must be independently verified before any nonempty
application write; that implementation and arbitrary ranges remain open.

`python3 -B scripts/elm_manifest_oracle.py PINNED_ROOT --binary RENOVO`
compares nine actual source schemas with the fixed Elm extractor, then
14 actual source exact-literal lookups (two real datasource identities,
seven catalogs each) with the native selected scopes and expected holds.
The fixed source-only run succeeded for all nine schema cases and 14
lookups, with fake in-process catalogs and no network/worker execution.
The fresh isolated official Rust 1.101.0 build subsequently passed all
654 selected tests (16 environment skips) and focused all-feature Clippy
with warnings denied, including source-backed Elm compiler dep-name
alias filtering and denied source-less alias matching. The fixed native
binary SHA-256 is
`c258a85f4aec678a9ea3b9fd407883285e10c9a22cdcd3cc3829460545f88707`.
All nine source/native schemas (ten declarations), 14 exact upstream
lookups and 28 native comparisons passed, with 12 ordinary application
graph holds and six exact empty-application compiler text edits.
The pinned source's lookup and artifact calls were local synthetic
responses, not actual Elm registry or solver execution.

The previous exact optimized preview first passed 21/21. The sole
input change in the provider matrix is the Elm synthetic invalid
package-only application becoming a valid compiler-only application
and its catalog key moving from `elm-package:elm/core` to
`github-tags:elm/compiler`. Normalizing just that old dependency's
two identity fields yields the **entire** same 123-dependency plan,
including all unchanged group/job ordering and bytes. All other 20
preview records remained exactly unchanged. The updated one record's
input SHA-256 is `046e794bdb820c5567c2b7d021b2f320b7aeeefbb22bda16b9ff44a97d8c272f`,
output SHA-256 `98f5cd5982ed82af9f31a68f1df9290afbe6be900cd332d970bad21635a98207`;
all 21 fixed preview checks passed again.

## Explicit reviewed application dependency graph proposal

The subsequent independent `verify-elm-application` candidate implements
only the pinned application artifact consistency check, not a general Elm
solver. Its request carries the exact application path/base/original bytes
and SHA, caller-reviewed complete update group, and every old/new published
package descriptor with an exact immutable `package/version/elm.json`
endpoint, body SHA-256 and matching embedded package identity. It requires
canonical stable exact application versions and inclusive-lower,
exclusive-upper Elm package constraints. Both original and proposed
compiler and every runtime dependency edge of **every** listed package
(including stated indirect and test packages) must match the stated
versions. Published package test dependencies are ignored as in the
pinned artifact check. All supplied descriptors are consumed exactly;
missing/extra/duplicate/foreign package or URL/hash, stale source or
unselected byte changes are rejected. Duplicate role occurrences are
held even when the pinned source accepts identical repeated versions,
because the current ordinary group identity cannot distinguish both
source spans. No unpublished registry authenticity is established from
caller-provided digests; the report is explicitly not executable.

`python3 -B scripts/elm_graph_oracle.py PINNED_ROOT --binary RENOVO`
uses the actual pinned `updateArtifacts` with process-local HTTP mock
receipts: matching and joint changes, compiler interval, inconsistent or
unlisted dependency, missing published manifest, duplicate identical role,
wrong embedded identity, and unused receipt. The stricter native identity
and membership holds are deliberate, not a claim that the upstream
artifact source always performs those checks. Generic ordinary write and
committed stage/restore remain held. This is a separate read-only proposal
proposal; no actual registry, compiler,
branch, deployment or human approval has been performed by this mode.

The fixed source-only actual `updateArtifacts` run passed all ten
artifact observations, including exact HTTP request rosters on each
synthetic application. Native replay on the same fresh hashed CLI passed three exact graph
proposals and all 12 intentional negative/held controls; the independent
constraint tests were included in the 654/654 target and all focused
Clippy checks passed. The explicit proposal remains non-executable and
ordinary application graph writes remain held.
