# Compatibility and release boundaries

**Preview only.** Start with a read-only snapshot and compare the resulting
groups and edits against the [pinned Renovate revision](upstream.md).
A successful parse does not establish safe publication.

## What the tests cover

| Layer | Evidence | Boundary |
| --- | --- | --- |
| Manifest editing | [123 built-in fixtures](../tests/provider_matrix.rs) exercise extraction, grouping, exact replacements and a clean second plan. | [117 names overlap](provider-inventory.md) the 124 upstream manager names. Each fixture covers a literal form. Dynamic expressions and other forms can go undetected. |
| Configuration | [Planner tests and reference captures](oracle.md) exercise selected presets, ordered rules, grouping and version selection. | [JSON5, regex and JSONata subsets](planner.md) only. No executable config, arbitrary queries or complete Renovate preset expansion. Group names do not establish branch ownership. |
| Release data | [88 fixture identifiers](../tests/registry_matrix.rs) include all 86 pinned datasource names and two additional names. [Public samples](providers.md#public-metadata-provenance) exercise npm, crates.io and RubyGems. | Single-page parsing. Four identifiers are metadata only. Version ordering covers selected SemVer, numeric, hosted runner and Docker cases. The 58 upstream versioning modules have no general equivalence guarantee. |
| Lookup and execution | [150 approved manager and datasource pairs](../tests/lookup_matrix.rs) bind reads to repository, workspace, manager, datasource and package. | Automatic public planning permits only reviewed npm, Bun, Cargo, Bundler and Go module inputs. The supervisor must control credentials, destinations, pagination, worker isolation and egress. |
| Artifacts | [Lock checks](lockfile.md) validate narrow npm, Bun, Yarn Classic, pnpm, Cargo and Bundler leaf upgrades. [Job tests](../tests/provider_boundaries.rs) separate Bun and npm changes within one group. | Graph changes need independent verification. Bun catalog edits do not regenerate Bun locks. No general shared-lock resolver. |

## Configuration and planning evidence

The [provider inventory](provider-inventory.md) counts manager and datasource
identifiers. Selector support varies by manager. These checks use the pinned
revision and frozen synthetic releases.

| Feature | Verified behavior | Remaining boundary |
| --- | --- | --- |
| Grouping | Nine [grouping snapshots](../fixtures/oracle) compare 61 groups and 148 update records, including repeated cases across snapshots. The monorepo case uses 24 source URLs for 20 explicit presets and 24 near misses. | Embedded monorepo selectors cover 21 package-based IDs, 45 repository IDs and nine organizations. The [pinned monorepo catalog](planner.md#pinned-monorepo-catalog) enables 479 rules individually or together with explicit source metadata. Two query-bearing URLs are excluded. The [recommended projection](planner.md#recommended-group-override-identity) matches both captured slug collisions. Generic policy keeps its original identities. |
| npm sections | [Two rule orders](../fixtures/dep-types/npm.reference.json) exercise ten declarations in two manifests. `matchDepTypes` distinguishes runtime, development, optional, peer and package manager declarations, including npm aliases. | Requires original npm manifests. Ambiguous identities fail. An npm datasource on a different manager does not imply npm section support. |
| npm ranges | The [range capture](../fixtures/npm-ranges/selection.reference.json) records 13 cases in four modes. Explicit `rangeStrategy: "auto"` checks stable three-part pins, caret and tilde declarations against the original npm section. | Omitted strategy can raise compatible floors. Auto permits bounded caret peer widening. Two upstream auto decisions were lockfile-only and produce no manifest change here. General lockfile-only scheduling remains unavailable. |
| Scheduling | [24 schedules at 24 instants](../fixtures/schedules/utc.reference.json) cover UTC cron, selected text forms, calendar boundaries and overnight windows. Release-age tests include compact durations such as `7days`. | A trusted clock is required. Fixed Etc/GMT offsets are supported. Regional schedules require 1970–2099 and embedded IANA names. Host tzdata is ignored. The default release-age buffer is zero, versus 30 minutes upstream. |

Root `minimumReleaseAgeBehaviour: "timestamp-optional"` is available in
explicit read-only `plan` for snapshots containing only exact stable,
unaliased npm production or development declarations. The check reads every
supplied `package.json`, including declarations omitted by extraction.
`optionalDependencies` and `peerDependencies` must be absent or empty objects.
Known timestamps
still enforce the cutoff. Unicode escapes in the JSON5 key or value are
decoded before validation. Duplicate keys, preset-only optional behaviour,
scoped behaviour overrides, ranges, aliases and mixed managers are held.
Migration, evidence, patch and digest verification retain required-mode
validation. [Migration walkthrough](migration-walkthrough.md)

On the 13 synthetic npm range cases, explicit `auto` includes the peer widening
case in the manifest comparison. Explicit `replace` matched all 13.
Explicit `bump` matched all 13 after the harness supplied an audited v3
graph for the three locked cases. The omitted strategy differed in 11
cases. Use explicit `auto` for the tested Renovate manifest behavior, or the
[read-only default projection](planner.md#read-only-renovate-default-projection)
to compare the supported original policy without changing its bytes. The
projection does not change the legacy `plan` entry point or generate lock-only updates. In the three hash-checked public
projects, `auto` and `replace` both produced zero changes using only the
locked releases. The omitted strategy raised three compatible floors.

Both original JSON5 files in the [public replay](public-replay.md) use
`config:best-practices` and fail configuration validation. The planner does
not implement the full `config:recommended` or `group:recommended` bundles,
arbitrary `matchJsonata` expressions, repository-controlled automerge or
post-update operations. A control plan with a different policy cannot establish
equivalence. [Inspect raw configuration](planner.md#inspect-a-configuration)
before testing a repository snapshot. The report contains counts only.

## Separately scoped adapters

Seven upstream names are absent from the literal manifest matrix. Each
has a separate contract. The [boundary tests](../tests/provider_boundaries.rs)
keep these paths outside the automatic lookup policy. The 117 overlapping
fixture names plus these seven account for the 124 pinned identifiers.
That count measures names only. It says nothing about release readiness
or equivalence to the full upstream implementation.

| Upstream name | Entry point and evidence | Constraints |
| --- | --- | --- |
| `custom.regex` | [Configured captures](../tests/custom_manager.rs) | Supported expressions and supplied releases only. |
| `custom.jsonata` | [JSON projection](../tests/custom_json.rs) | Static projection and exact source spans. No general JSONata evaluation. |
| `git-submodules` | [`branch-gitlink`](../tests/git.rs) | One existing Gitlink at an approved base, path and object ID. No submodule fetch or checkout. |
| `homebrew` | [`verify-homebrew` and `branch-homebrew`](../tests/homebrew_archive.rs) | Restricted [Formula grammar](lockfile.md#paired-homebrew-formula-updates) and separately approved archive digest. No Ruby execution. |
| `batect-wrapper` | [`providers::batect::apply`](providers.md#reviewed-batect-wrapper-pair) | Both reconstructed wrappers must match reviewed release digests. No script invocation. |
| `hermit` | [`providers::hermit::inventory` and `plan`](providers.md#hermit-link-inventory-and-approved-transitions) | Proposed symlink changes for an unchanged command set. No binary installation. |
| `copier` | [`providers::copier::verify`](providers.md#independently-reviewed-copier-snapshots) | Two independently approved text snapshots with one changed revision. No generator invocation. |

Artifact approvals belong to a trusted supervisor. A repository cannot
authorize its own release, checksum, generated files or path changes.
Library-only verification does not publish changes.

## SCM input contracts

The [offline reader](lifecycle.md#joining-an-scm-response-to-publisher-state)
joins a trusted ledger to supplied open requests. The [ten synthetic replay fixtures](lifecycle.md#independent-target-observations)
exercise the CLI and library with matching and stale target evidence.
Each deployment must authenticate its snapshots and check completeness.
These tests do not establish live server compatibility.

| Platform | Required identity and scope | Remote commands |
| --- | --- | --- |
| `github` | Numeric repository and bot IDs, base branch, PR number, head ref and SHA. [Pinned replay](github-scm.md#offline-replay) adds a verified target observation. | [Read-only list reconciliation](github-scm.md) also requires owner ID and base SHA. [Staging and draft creation](publication.md) use separate approvals. |
| `gitlab` | Numeric target and source project IDs, author ID, project-local IID, target and source branches and SHA. [Strict replay](gitlab.md#offline-replay) also checks the namespace, target branch tip and detailed diff. | [Status only](gitlab.md) checks one approved branch pair on GitLab.com. It does not establish author ownership. |
| `bitbucket-server` | Numeric IDs, full branch refs, both commit hashes and approved base SHA. Optional independent target tip. | Offline only |
| `gitea`, `forgejo` | Numeric repository IDs and branch refs. Optional [supervisor projection](../tests/scm_projection.rs) binds an independent observed target and each PR base SHA. | Offline only. No assumption about native API response shapes. |
| `azure`, `bitbucket` | UUIDs, observed PR hashes and approved base SHA. [Optional independent target observations](lifecycle.md#independent-target-observations) check empty pages too. | Offline only |
| `codecommit`, `gerrit` | [Vendor-specific identifiers and evidence](lifecycle.md#joining-an-scm-response-to-publisher-state) plus optional independent target tip. | Offline only |
| `scm-manager` | HAL pages, namespace and repository name, source and target Git refs. | Offline only |

`local` uses Git commands and has no PR reader. Missing pages, incomplete
plans and conflicting ownership cannot authorize cleanup or mutation.

## Remaining P10 work

Expand real-world grammar and versioning comparisons, validate pagination and
authentication against deployed services, and rehearse recovery before
enabling any unattended publication. See [release gates](progress.md).

## Best practices inspection

`renovo inspect-best-practices` reads at most 1 MiB of JSON5 on stdin.
The report contains explicit operational option counts at the root and in
package rules, the number of custom managers, and fixed reasons why execution
is held. Counts measure occurrences rather than the final effect after
precedence and inheritance. No repository name, package, patterns, arbitrary
commands or supplied value appears in the report. A present boolean override
can be false. Its presence still matters when comparing policies.

Use the inspection to distinguish valid operational intent from malformed
input. It cannot grant authority to update, enable automatic merging or start
a post-update process. A successful inspection always reports
`full_config_supported: false`. The normal planner still rejects the original
two policies. Any migration must preserve rule ordering and separately
resolve dashboard, merge, lock maintenance and publication settings.

The group, age and custom manager controls cover distinct parts of
the workflow. They do not imply general compatibility for the best practices
bundle or permission to run repository-supplied commands.

Use `renovo inspect-best-practices-ages` with the same input to inspect
the minimum age, buffer, total seconds and sources for 20 fixed policy
queries. They combine npm production and development dependencies,
GitHub Actions and a custom regex npm dependency with five update types.
The synthetic name is `tool` at `1.2.3`. The probes never fetch packages
or predict eligibility for an actual release. The top-level age alone
cannot establish the effective wait. The pinned npm preset can override
it, then a matching local rule can change it again.

For these queries the npm and GitHub Actions manager settings override
the repository age and buffer independently before the preset and local
package rules apply. A value from this layer reports `manager` as its
source. For example, npm can retain its one-hour manager buffer while
the preset sets a three-day age. An explicit null GitHub Actions buffer
clears the inherited wait margin. The npm block does not set a buffer
for custom regex updates that happen to use the npm datasource.
Per-update-type age blocks remain outside the inspection contract.

`renovo inspect-best-practices-groups` uses the same fixed probes to
report whether a group name applies and the values of `automerge` and
`platformAutomerge`. The command never returns group names. It accepts
the leading best-practices preset with optional `group:allNonMajor`
and `group:definitelyTyped` companions. The group and age reports can
evaluate supported JSONata comparisons on `manager`, `datasource`, `depName`,
`packageName`, `currentValue` and `updateType`. The probes omit release flags
and some dependency types, so JSONata terms on those fields are rejected. A positive flag is an observation only.
The output grants no authority to publish, approve or merge.

`renovo inspect-best-practices-ranges` compares configured and effective
npm range strategies. Its 16 fixed probes combine runtime, development,
optional and peer declarations with direct or aliased names and exact
or caret requirements. The manifest is `package.json`, the registry
package is `tool`, the alias is `alias`, and the base version is 1.2.3.
Without an argument the command accepts raw JSON5 configuration.
With `--manifest` it accepts a JSON object with `schema: 1`, a JSON5
`config` string and a strict JSON `manifest` string, each up to 1 MiB.
It counts declarations by section, configured strategy and effective
strategy without returning names, versions or configuration values.
The report excludes engine metadata and covers up to 4,096 direct
declarations in the four sections above, plus exact npm or pnpm
`packageManager` versions within that limit. Supported requirements
include stable three-component pins, caret and tilde ranges, their npm
aliases and direct wildcard stars in peers. Unsupported requirements,
duplicate JSON keys, workspace declarations and overrides reject the
request. Neither mode resolves releases or triggers edits.

The pinned best-practices bundle applies a development pin rule after
root and manager settings. A later matching rule can override it.
For these simple npm requirements, `auto` resolves to `widen` for peers
and `update-lockfile` for the other sections. The inspection accepts the
same two optional companion presets as the group probes. It rejects
nested rule presets and range rules requiring source URL, resolved
current-version or category metadata.

The public comparison checks all 16 probes per configuration and separately
compares native counts to the upstream strategies of 24 actual npm declarations. All 16 real
development declarations received `pin`, including 11 in a repository
whose root strategy is `bump`. These observations do not grant permission
to pin an existing range, edit a lockfile or execute the original bundle.

### Missing release timestamps and npm synchronization

`renovo inspect-best-practices-ages --npm-checks` applies the age policy
to a fixed development dependency (`tool` at 1.2.3 in `package.json`)
with no release timestamp. The command without the flag retains its
original twenty probes. The optional mode accepts the same companion
presets as the range inspection and rejects nested rule presets.

The pinned npm preset clears the wait for `pin`, `replacement`,
`lockFileMaintenance`, `bump`, `lockfileUpdate` and `rollback`.
A later matching package rule can restore a wait. For both public
configurations these six checks are clear, while `pinDigest` waits
261,000 seconds including the buffer. Major, minor and patch checks wait
606,600 seconds for pi-speed-mode and 261,000 for eslint-plugin-with-tsc-error.
The pinned comparison validates all ten checks for each configuration.

Both policies have strict internal checks and a configured three-day
package manager floor. Synchronization is disabled, so the synchronized
age is null. This does not predict legacy npm command flags or authorize
an update. The probes neither resolve releases nor start a package manager.

### Candidate policy on real npm manifests

`inspect-best-practices-candidates` accepts a schema 1 JSON object containing
the original JSON5 `config`, a strict JSON `manifest` string, and an ordered
`candidates` list. Each candidate has `dep_type`, the local `dep_name`,
an exact stable `target`, and optional `publication_age_seconds` (null for
a missing timestamp and a negative integer for a future timestamp). The
schema and entire manifest must validate; unknown declarations, unsupported
siblings, workspace/override inputs, non-increasing or unstable versions,
and rules needing unavailable metadata reject the whole report.

The command computes major/minor/patch relative to each literal numeric
lower bound. It reports the configured and effective range strategy,
effective release-age duration, timestamp presence, the **age-only** pending
decision and the three independent automerge flags/types. Local aliases
and ordered package rules retain their identities during matching; the
returned rows expose only these fixed fields in caller order. It does not
return dependency or group names, authorize an action, predict eligibility
under every upstream rule, or change the ordinary planner's fail-closed
behavior. It does not prove that the supplied target exists, classify
against a resolved lock version, evaluate schedules or vulnerability
exceptions, resolve replacements, execute post-upgrade tasks, or create PRs.

The pinned best-practices oracle exercises both original public policies
against actual npm declarations. Each supported literal declaration has one
synthetic patch, minor and major target. For each, test missing and future
timestamps, one second before and exactly at the three- and seven-day
cutoffs including the default 30-minute buffer. The wildcard peer
declarations remain outside numeric target classification. The oracle
compares all ordered fields against Renovate and repeats the comparison
after semantic migration. A successful result does not remove the
`full_config_supported: false` hold.

### Resolved preset inventory versus native support

The same pinned reference resolves the original ESLint and Pi policies to
793 and 796 package rules, respectively. Keep the full surface alongside
the candidate comparisons. These counts are field occurrences, not distinct
semantics or implementation coverage.

| Effect or matcher | ESLint | Pi |
| --- | ---: | ---: |
| Root option names | 15 | 13 |
| `groupName` | 538 | 540 |
| `matchSourceUrls` | 464 | 464 |
| `matchCurrentVersion` | 118 | 118 |
| `replacementName` | 165 | 165 |
| `replacementVersion` | 157 | 157 |
| `replacementNameTemplate` | 5 | 5 |
| `versioning` | 23 | 23 |
| `allowedVersions` | 10 | 10 |
| `pinDigests` | 3 | 3 |
| `abandonmentThreshold` | 4 | 4 |
| `semanticCommitType` | 16 | 16 |
| `prBodyNotes` | 7 | 7 |
| `changelogUrl` | 8 | 8 |
| `minimumReleaseAge` | 5 | 10 |

The independent reference inventory is a locked comparison in the public
best-practices oracle. It does not imply support for a rule's complete
effects. Replacement selection, arbitrary source/version predicates,
versioning transitions, abandonments, semantic messages, dashboard
operations, PR limits, maintenance and approved post-update effects retain
their own end-to-end acceptance gates. Do not reduce the full policy support
denominator to the fields exercised by the installed candidate probe.

### Actual candidate group comparison

`inspect-best-practices-candidate-groups` validates the same direct npm
manifest and ordinary candidate domain, with the digest-pinned upstream
monorepo catalog as a string in `catalog`. The input candidates have
`dep_type`, `dep_name`, `target`, an explicitly present `source_url`
(string or null), and independently reviewed `expected_group_name` and
`expected_group_slug` (strings or null).

The check uses the complete 536 grouping-rule projection of the pinned
config bundle, then the two reviewed companion presets and ordered local
rules. A later literal group name regenerates an already-present slug
when the rule does not set one, while a previously un-slugged group remains
un-slugged. Group labels themselves never appear in the response; a mismatch
returns its input index. Dynamic local group templates, unsupported inferred
slugs, unknown declarations and an unverified monorepo catalog fail the
whole request. This is a raw group-field comparison. It does not compare
the final branch name or publish a group.

The public comparison uses all stable literal declarations and one
synthetic patch/minor/major target per declaration, with explicit absent
source metadata. The upstream group labels and slugs are independently
resolved and fed to the native verifier. It repeats the checks on the
semantically migrated configuration and runs the separate source URL
grouping oracle. In particular, the ESLint companion groups and Pi's
local dev-dependency group must preserve exact labels/slugs and the
pinned oxlint monorepo assignment must survive a major update. These
observations are not full-config support or approval to update a lock.

### Local candidate-policy verification

The candidate built with Ohm Rust 1.100.0-18 and mold passed 503 selected
library and CLI Nextest cases, with 13 environment-dependent cases outside
that selection. All selected Clippy targets passed with warnings denied.
The best-practices Python suite passed 32 tests. Against the digest-checked
Renovate source and both unmodified public JSON5 policies, 252 ESLint and
108 Pi candidate age/range/merge observations matched, as did 42 ESLint
and 18 Pi literal group-name/slug observations. The migrated forms matched
again. The full pinned resolved-policy inventory and existing partial
probes also passed. These are offline, scoped comparisons; the complete
original policies, shared lock resolution, publisher and production gates
remain open.

The explicit `verify-npm-lock-only GROUP BASE_SHA` path proposes a bounded
root npm v3 resolution advance without editing the declared requirement.
It is distinct from the locked-only *floor* binding on
`verify-npm-update`, and from the advisory `inspect-npm-lock` comparison.
The exact group and snapshot must contain the original root manifest and
lock, an ordinary stable caret or tilde declaration, a strictly newer
installed version that satisfies that same declaration, and independently
reviewed old/new script-free archive receipts. The complete flat graph,
incoming constraints, retained roots and exact node bodies are checked
before and after changing only the selected version, locator and integrity
spans. The entire input manifest and all other lock bytes remain unchanged.
The result contains only the proposed lock file. This path does not execute
a package, create a branch, authorize a worker or alter ordinary plan
semantics; unsupported ranges, general graph changes, nested installation
or unreviewed receipts continue to hold. Independent safety and publication
gates are still necessary.

The new synthetic comparison uses actual npm 11.21.3 with an inert generated
package registry restricted to an ephemeral loopback origin. Its baseline
and updated lock retain both root ranges and the third installed record;
the two selected versions advance within their original ranges. Only the
synthetic registry origin in the emitted locks is normalized to the canonical
locator required by the verifier. The independent frozen installation
uses the local origin again and never contacts an external registry.

Additional explicit stable literal versioning profiles use the pinned
reference for canonical declarations in Cargo, Bundler, pip requirements,
Maven, Gradle, GitHub Actions and Go modules. The bounded Cargo profile
distinguishes implicit caret requirements from exact equals-prefixed
requirements, including zero-major boundaries. In-range resolution
changes do not produce a manifest advance. An unsupported workspace or
existing Cargo lock is held, rather than declaring its artifact plan
complete. The initial explicit Go module profile accepts only fully versioned stable
v-prefixed labels, with the existing Go module-path major check still
enforced. The restricted Actions numeric tag expansion is described below. The ordinary Go datasource's pinned default
is SemVer, not the explicit `gomod` profile.

The read-only raw-default projection uses the reviewed Cargo, Ruby,
PEP 440, Maven, Gradle and Actions profiles only when no explicit root or
matching rule comparator overrides them. Unsupported ranges, coercions,
qualifier grammars, and partially known catalog labels are refused rather
than discarded. These canonical slices are not full implementations of the
seven upstream versioning modules, and no new artifact or publication
authority is implied.

For the separate GitHub Actions versioning profile, canonical numeric
floating action refs now compare within their existing major/minor
line and select a changed line only when its literal tag exists in the
approved catalog. A fallback from a major to a more precise observed
minor or full tag (or from a minor to an observed full tag) is acceptable.
Equal numerical labels retain the stable observed precision tie-break;
a tag is never synthesized from an unobserved release. The raw default
projection uses the same bounded selection. An upstream precision
reduction, mixed-prefix catalog, ambiguous all-numeric object identifier,
or a floating release-age policy remains explicitly held rather than
broadening an existing pin or approximating the timestamp of a re-tagged
floating alias. Other action inputs and digest-pinned references keep their
existing separately verified precision and metadata rules. Standalone provider edits
retain their existing matching-precision guard; fallback is accepted only
when the trusted plan selects an observed more-specific ref, and its exact
manifest transformation is independently reconstructed.


The canonical Maven and Gradle coordinate profiles also recognize one,
two and three numeric components in the existing structural manifest
readers (POM, direct Gradle dependency and Gradle version catalog).
Candidates and release timestamps are bound to the literal reviewed
label rather than a generated padded SemVer. The fixed Maven comparator
considers trailing zeroes equal and its lookup chooses the last input
spelling on a tie; Gradle orders longer numeric token sequences higher
when their otherwise equal candidate tuples compete. Unknown qualifiers,
dynamic constraints, prefixes, leading zeros and component overflows
remain outside this canonical profile.

A bounded pinned lookup matrix timed out, and an instrumented second
run stopped on the Gradle case `1.2` against only `1.2.0`. The versioning primitive
orders the latter higher and reports the same major/minor/patch tuple.
The native narrow profile intentionally holds a catalog with that
advance ambiguity, including two mixed catalogs where the pinned
lookup can otherwise select greater releases. It neither fabricates
an update kind nor treats the timeout as parity. A pure upstream
comparator probe and ordinary bounded lookups are independently
reproducible with `scripts/coordinate_width_oracle.py`. Exact resulting
manifest bytes and the release age boundary use the same raw selected
label; standalone edits and unverified Gradle companion artifacts
keep their existing guards. Qualifier ordering, dynamic ranges and
the full upstream Maven/Gradle modules remain open.

The official targeted comparison of this precision slice used Rust 1.101.0
and mold with 608/608 selected tests (16 retained environment skips) and
Clippy with warnings denied. The fixed CLI SHA-256 was
`429784fb3836fcca3b2eca6183c547e4b17fa657f68649808d13216b904e029f`.
The fixed source oracle passed 19 full lookup scenarios plus five direct
comparator observations; native explicit/default/cross-manifest comparison
matched 48 cases, checked 25 exact manifest transformations and held ten
explicit ambiguous Gradle precision decisions. The existing Maven/Gradle
age comparison (ten scenarios, 30 candidate/40 decoder observations),
54/104 prior ecosystem reference profiles and 18 typed Gradle review
profiles (52 decisions, seven eligible, twelve incomplete) remained exact.
These targeted successes are distinct from a later complete integration
and unresolved Gradle equal-tuple lookup behavior.

### Additional literal package manager profiles

The reviewed canonical three-component Composer, Bazel module and generic
Devbox profiles are tied to their independently extracted declaration
and concrete package identifier. Composer's default exact literal can
replace with an actual selected release; its default caret projection
holds in-range manifest edits and chooses the upstream caret lower bound
when advancing outside the reviewed current range. This range value is
not a concrete archive or supervisor receipt. A caret without a satisfying
observed current release is held (the pinned source can skip it as invalid).
General Composer constraints, PHP runtime packages, repository overrides,
lock/solver state, stability and platform options remain open. The
bounded manifest profile refuses unsupported shapes instead of silently
ignoring the PHP or other declarations.

Bazel module comparison uses the default registry scope and holds a
sibling .bazelrc (including ambiguous aliases) until registry imports and
identity overrides can be independently interpreted. An unrelated directory
is not a new owner. Devbox's manager-provided comparator overrides for
nodejs, ruby, python, jdk, postgresql and go are explicitly outside its
generic numeric package mode. Artifact checks for Bazel/Devbox remain
separate from these reviewed version choices.

The fixed extraction probes also document real upstream identities not
covered by the old literal fixture names: Swift's current value includes
the complete `from: "1.2.3"` expression, Conan's package lookup identity
includes version and user/channel, Elm also emits the compiler dependency,
and the actual Unity manager reads both Editor version and corresponding
revision in ProjectSettings/ProjectVersion.txt (not the locally modeled
Packages/manifest.json package fixture). These observations are not
positive native manager-parity assertions and must remain distinct in the
capability backlog. Likewise exact Hex selection can introduce an explicit
equality operator and Haskell PVP has distinct supported range behavior.
