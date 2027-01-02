# Offline configuration and update planning

The planner accepts a strict subset of Renovate JSON5. The CLI loads a single
configuration string. Library callers can use `planner::plan_layers` for inherited
configuration, repository overrides and an explicit map of captured presets.
Name lookup cannot open files or make network calls. Unknown presets, cycles,
over-budget inheritance, unsupported keys and malformed expressions are errors.

Layers are applied in call order. Within a layer, parents in `extends` expand
left to right before local options. Package rules append in that same order.
Later matching rules override individual fields. Top-level `enabled: false`
skips the repository. A manager or file filter excludes a dependency before a
release lookup, so ignored inputs do not create spurious missing-release warnings.

## Package-rule glob boundaries

In `matchFileNames`, `matchPackageNames`, `matchDepNames` and
`matchSourceUrls`, ordinary wildcards match within a slash-delimited
segment. For instance, `*.json` selects root manifests and
`**/package.json` also selects nested ones. A repository selector like
`https://github.com/org/*` excludes deeper paths. The exact positive
pattern `*` matches every present value, including scoped packages.
The negative pattern `!*` excludes single-segment values only. Regular
expressions, including inverted expressions, keep their existing behavior.

`matchFileNames` also supports one set of literal alternatives per
path segment. For example, this rule selects `package.json`
outside two directory trees.

```json
{
  "packageRules": [{
    "matchFileNames": ["**/package.json", "!@(web|.ci)/**"],
    "groupName": "Shared packages"
  }]
}
```

The leading `!` excludes both alternatives. A list of only exclusions
starts with all files eligible. The glob is limited to 4,096 bytes and
each of the 2–32 alternatives to 128 bytes. Use ASCII letters, digits,
periods, underscores, hyphens, `@` and `+` inside the alternatives.
Literal prefixes and suffixes are allowed. For example,
`apps/@(foo|bar)-client/**` selects both client trees while excluding
`apps/bar-server`. A filename such as `package.@(json|toml)` matches either
extension. Multiple segments may contain alternatives if the product of
their arm counts is at most 32. For example, `@(web|api)/@(tools|lib)/**`
matches four directory combinations. A leading negation excludes all four.
Other path segments can use `*` and `?`. Nested alternatives
and wildcards in the segment containing the alternatives fail validation.
An escaped operator such as `\@` retains its literal meaning.

The same bounded alternatives work in `matchPackageNames`, `matchDepNames`,
`matchManagers`, `matchDatasources`, `matchDepTypes`, `matchUpdateTypes`,
`matchCategories`, `matchSourceUrls` and the scalar `matchCurrentValue`.
For example, `1.@(0|1).0` selects declarations of `1.0.0` and `1.1.0`
while excluding `v1.0.0`. A source pattern such as
`https://@(github.com|gitlab.com)/example/@(core|tools)` requires source
metadata and does not select nested paths.
For example, `"matchPackageNames": ["@scope/@(core|tools)", "!@scope/tools"]`
selects only the scoped core package. For an npm alias, `matchDepNames`
tests the local name while `matchPackageNames` tests the registry identity.
The [public grouping replay](../scripts/public_grouping.py) compares a
four-manager allowlist with inclusive and exclusion-only alternatives on
the same npm, Cargo, Go and Bundler manifests.

For update types,
`"matchUpdateTypes": "@(minor|patch)"` selects minor and patch updates.
`["!@(minor|patch)"]` excludes both. Matching is case-insensitive for
globs. A rule inherited from a preset can add alternatives to an existing
selector list. The planner compiles the merged list once, before examining
dependencies. The [group comparison](../scripts/group_case_oracle.py)
exercises both positive and negative alternatives with the pinned matcher.

When upgrading, review rules that relied on a single wildcard crossing a
slash. This change does not affect custom manager file discovery or path
filters. Matching uses the package file supplied by the manager. It does
not consult additional lock file paths or implement all minimatch syntax.
Run `python3 -B scripts/matcher_oracle.py CHECKOUT --binary target/debug/renovo`
to compare 148 selectors on 24 npm dependencies with the pinned reference.
The same command compares five rendered dependency labels and their four
resulting branch partitions with Renovate's `applyUpdateConfig`.

## Inspect a configuration

Run `renovo inspect-config < renovate.json5` with one raw UTF-8 JSON5 document.
The command reports four counts. It never prints option names, values, preset
names or parser messages from the document.

| Field | Meaning |
| --- | --- |
| `unsupported_root_keys` | Unknown top-level fields |
| `unsupported_rule_keys` | Unknown fields counted separately in each package rule |
| `unresolved_extends` | Direct preset references unavailable in their scope using built-ins alone |
| `malformed_config` | 1 for invalid JSON5, duplicate keys, exceeded configuration limits or invalid retained settings, otherwise 0 |

Successful inspection returns a report even for malformed JSON5. Check all
four counters before proceeding. Invalid UTF-8 fails with a generic diagnostic.
Inspection does not migrate the input, load manifests or verify that required
source URLs, timestamps or dependency types are available. Run `plan` with
the actual snapshot to validate those inputs.

### Inspect lock file maintenance windows

Run `renovo inspect-maintenance 1704067200 < renovate.json5` to inspect
the repository's maintenance policy at an explicit Unix second. The output
contains `maintenance_window` (`disabled`, `inside_window` or `outside_window`)
and `other_root_fields`, the count of unrelated root fields left unevaluated.
This read-only diagnostic never examines lock files, chooses a manager,
authorizes updates, invokes tools or creates jobs. The planner still rejects
the full maintenance policy and `config:best-practices`.

Maintenance defaults to disabled. When enabled without an explicit schedule,
it runs early Monday, 00:00 inclusive to 04:00 exclusive, in the configured
timezone (UTC by default). The inspector recognizes `:maintainLockFilesWeekly`,
`:maintainLockFilesMonthly` (first day, same hours), `:maintainLockFilesDisabled`
and the weekly intent in `config:best-practices`. The grouping presets
`group:allNonMajor` and `group:definitelyTyped` leave the window unchanged.
Root presets apply in order. A disabled preset retains the inherited schedule.
In `lockFileMaintenance`, explicit `enabled` and `schedule` override inherited
values. Nested `schedule:weekly` or `schedule:monthly` presets only supply
a missing schedule. An empty schedule removes the time restriction.
Unsupported presets, manager overrides and scheduling options in package
rules fail inspection. Unrelated settings such as automerge, release ages
and custom managers are counted without evaluating or validating them.

Run `python3 -B scripts/maintenance_oracle.py RENOVATE_ROOT --binary target/release/renovo`
to compare 16 profiles at 10 instants using the pinned preset resolver and
scheduler. Pass `--public DIRECTORY` to substitute the two hash-checked
public JSON5 configurations for their synthetic preset lists on the Renovo
side. The reference receives only fixed preset lists for those cases.

### Inspect an npm maintenance target

`renovo inspect-maintenance-targets 1704067200` reads this snapshot from stdin.

```json
{
  "schema": 1,
  "config": "{extends:[':maintainLockFilesWeekly']}",
  "files": {"package.json": "{\"dependencies\":{\"demo\":\"1.2.3\"}}"}
}
```

This example reports `npm_maintenance_intent: true`, `inside_window` and
`missing_lock`. The pinned npm manager can propose maintenance without
a lock file. The proposal also exists outside the scheduled window.
The inventory distinguishes `npm`, `pnpm` and `yarn` from `no_package`,
`missing_lock`, `multiple_locks`, `workspace` and `manager_conflict`.
Only root `package.json`, `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`
and `pnpm-workspace.yaml` are accepted, within 16 MiB total and 1 MiB each
for the manifest and configuration. Lock files count by nonempty presence
only. The report does not validate their contents, generate a lockfile
or authorize a job. The caller must include all applicable files.

`python3 -B scripts/maintenance_targets_oracle.py RENOVATE_ROOT --binary target/release/renovo`
checks the npm intent against pinned `extractPackageJson` and `flattenUpdates`
in eight cases. Local inventory checks are independent of the upstream
proposal. With `--public DIRECTORY`, the two public configurations, manifests
and locks are hash-checked. Only selected manifest fields and preset and
lock names reach the reference.

### Inspect recommended grouping policies

`renovo inspect-recommended-groups` assigns group names and slugs to
already classified updates. It accepts exactly `config:recommended` or
`config:best-practices` as its `preset`. This read-only operation does
not extract, select, schedule or authorize updates. Neither full preset
can be passed to `plan`.

Use the exact [pinned monorepo catalog](#pinned-monorepo-catalog) and
pass one through 1,024 updates. The entire JSON input must fit in 1 MiB.
For example, run the following from the prepared Renovate checkout with
the Renovo executable on the search path.

```sh
jq -n --rawfile catalog lib/data/monorepo.json '{
  schema: 1, preset: "config:recommended", catalog: $catalog,
  updates: [
    {manager:"npm", datasource:"npm", name:"commander", source_url:null, update_type:"major"},
    {manager:"npm", datasource:"npm", name:"commander", source_url:null, update_type:"minor"}
  ]
}' | renovo inspect-recommended-groups
```

The first assignment has `group_name: "commander"` and the second has
no group. Each update requires an explicit canonical HTTPS `source_url`
or `null` for known absence. The name must serve as both dependency and
package name. Supported update types are `major`, `minor`, `patch`, `digest`
and `pinDigest`. Results contain zero-based input indices, names and slugs.
`distinct_groups` counts unique nonempty label and slug pairs, excluding
ungrouped entries. This does not predict branch count or merge behavior.

Both pinned bundles contain 536 explicit grouping rules. They combine
479 monorepo rules, 55 recommended grouping rules and two major-only rules
for Commander and SimpleWebAuthn. Renovo checks the digest of the normalized
ordered rules before using them. No repository rules or overrides can be
submitted to this endpoint. Each response includes `scope` set to
`group_assignment_only`, `full_config_supported: false`, the excluded root
option names and the count of omitted package rules. The counts are 242 of
778 for recommended and 255 of 791 for best practices. Omitted policies
include replacements, versioning, file exclusions, security checks,
maintenance, dashboard behavior and PR presentation.

Run `python3 -B scripts/recommended_groups_oracle.py RENOVATE_ROOT --binary target/release/renovo`
to compare the rule digest and 34 classified updates per preset against
the full upstream `resolveConfigPresets` and `applyPackageRules` results.
The pinned sample has 13 distinct label and slug pairs for each preset.

## Merge behavior

The shape tests exercise the supported fields of the pinned Renovate
`mergeChildConfig` and `resolveConfigPresets` functions. The projection
omits descriptive prose from built-in selectors. For example, extending
both `packages:react` and `packages:vite` retains both occurrences of
the npm datasource and appends package name patterns in order.

| Option | Inheritance |
| --- | --- |
| `ignoreDeps`, `packageRules`, `customManagers`, `description` | Append in order, including duplicates. An empty child list keeps the inherited entries. |
| `matchCategories`, `matchDatasources`, `matchDepNames`, `matchDepTypes`, `matchManagers`, `matchPackageNames`, `matchSourceUrls`, `matchUpdateTypes` | Append selectors. A single string is normalized to a list first. |
| `matchFileNames`, `enabledManagers`, `ignorePaths`, `includePaths`, `schedule` | Replace. Empty path filter lists clear inherited path filters. |
| `major`, `minor`, `patch` | Merge `enabled`, `groupSlug`, `groupName`, `groupSingleUpdates`, `minimumGroupSize`, `schedule` and the supported release age fields individually. |
| `matchCurrentVersion`, `matchCurrentValue` | Declare each once in a rule and its inheritance chain. Conflicting inherited strings are rejected. |

A repository or rule description accepts a string or list of strings.
Description text has no effect on matching. `ignoreDeps` and file selectors
require lists. Unsupported options and malformed option shapes fail even
when a later layer would overwrite the offending value. Matching expressions
are compiled after inheritance. The current-version selectors are marked
mergeable in the pinned upstream schema, but combining two string constraints
there produced a character-indexed object. Renovo rejects that ambiguous
case instead of selecting one of the constraints.

### Scoped preset exclusions

Use `ignorePresets` at the root or in an individual package rule to
skip exact names before merging local `extends`. Names are case-sensitive.
One string or up to 128 strings are accepted. The first nonempty list
on an inheritance path takes precedence over lists deeper in the tree.
A sibling rule and a separately supplied configuration layer each get
their own scope. An exclusion cannot remove a rule already merged by an
earlier layer.

```json
{
  "extends": ["group:allNonMajor", "schedule:weekly"],
  "ignorePresets": ["schedule:earlyMondays"]
}
```

Here the nested Monday window disappears while the non-major group
remains. Renovo only resolves built-ins and explicitly supplied offline
catalog entries. Ignoring an unknown parent or a rejected bundle cannot
enable a configuration. References still count against the resolution
budget. Rules using exclusions and `extends` must retain a nonempty
matcher. The planner rejects exclusions inside flattened
`renovo:recommendedGroups` or `group:monorepos` projections. Fixed
best-practices inspections also require an intact policy. None of these
checks fetch a remote preset.

## Supported configuration

- Built-ins: `group:all`, `group:allNonMajor`, `group:githubArtifactActions`,
  `:disableRenovate`, `:enableRenovate`, `:disableMajorUpdates`, `:disableDigestUpdates`,
  `:separateMajorReleases`, `:combinePatchMinorReleases`,
  `:separatePatchReleases`, `:separateMultipleMajorReleases`,
  `:separateMultipleMinorReleases`, and `:ignoreUnstable`.
- Filters: `enabledManagers`, `ignoreDeps`, `includePaths`, `ignorePaths`.
- Rule arrays: `matchManagers`, `matchDatasources`, `matchFileNames`,
  `matchPackageNames`, `matchDepNames`, `matchUpdateTypes`.
  A positive match is required if any positives exist. Any matching negative
  rejects the candidate. Glob matching is case-insensitive. Regular expressions
  use Rust regex syntax with `/expression/`, `/expression/i` and optional
  leading `!` for negation. For an npm alias in the original manifest,
  `matchDepNames` selects the local key and `matchPackageNames` selects
  the registry package.
- `matchCurrentValue` tests the raw constraint. `matchCurrentVersion` tests
  its parsed version. `allowedVersions` applies to candidate versions.
  A bare numeric prefix fixes every specified component. For example,
  `1.2` admits `1.2.99` and excludes `1.3.0`. Use `^1.2` to allow the
  latter. This applies independently to each branch of a union.
  Version filters also accept Rust semver requirements, exact full versions,
  unions with `||`, inclusive hyphen ranges and regular expressions.
  In a hyphen range, a partial endpoint includes its entire release line.
  For example, `1.2 - 2.3` includes `1.2.0` and `2.3.99` but excludes `2.4.0`.
- Root and rule controls include `enabled`, `groupName`, `minimumGroupSize`,
  `separateMajorMinor`, `separateMinorPatch`, `allowedVersions`, and
  `ignoreUnstable`, `separateMultipleMajor` and `separateMultipleMinor`.
  When splitting release lines the planner picks the highest eligible candidate
  in each line. Missing lookups block every affected line. Root `major`, `minor`, and `patch` accept `enabled`,
  `groupSlug`, `groupName`, `groupSingleUpdates`, `minimumGroupSize`, `schedule` and release-age settings,
  merged field by field. A rule can override defaults for the matching update type.
  An update-type minimum must be a nonnegative integer. The highest effective
  minimum among the selected updates applies to the entire group. For example,
  a patch with a minimum of three and a minor with a minimum of two cannot
  form a two-update group. Digest blocks do not accept this option.
- Go major updates to v2 or later require an import path migration and are skipped.

## Literal JSONata package rules

`matchJsonata` accepts a nonempty array of up to 32 expressions in
`packageRules`. Expressions are alternatives. Inside an expression, join
exact, case-sensitive string comparisons with ` and `. The operators
`=` and `!=` compare one extracted string to one quoted literal. For
example, `depType != 'devDependencies' and packageName != 'example'`
excludes both a role and a registry name. Inequality requires the
same field evidence as equality. It cannot turn missing role evidence
into a match. It is unavailable on the platform function.

For candidate-specific grouping, use `"matchJsonata": ["updateType in ['minor','patch']"]`.
A list of positive `updateType` equalities or memberships, optionally joined
with `or`, maps to the existing `matchUpdateTypes` filter. Accepted literals
are `major`, `minor`, `patch`, `digest` and `pinDigest` with exact spelling.
Single-kind updates also support the corresponding positive flags
`isMajor`, `isMinor`, `isPatch`, `isDigest` and `isPinDigest`, either alone or
with `= true`. For example, `isMinor or isPatch` selects both update types.
Negative and false tests are unsupported because inactive flags can be absent.
A conjunction such as `isMinor and packageName='tool'` tests both the
candidate and the declaration. If there are multiple such alternatives,
each must have exactly one type predicate covering the same set of types
and at least one declaration test. Other conditions may also be separate
selectors such as `matchManagers` on the same rule. Combining the type
predicate with `matchUpdateTypes` or pre-lookup options such as
`rangeStrategy` is unsupported.

Use `$substring(packageFile, -12) = 'package.json'` to test the last
12 Unicode code points, or `$substring(depName, 0, 3) = 'lib'` to test a
prefix. The signed start counts from zero or, for negative values, back
from the end. A start before the beginning is clamped to zero. The optional
length is nonnegative. Each numeric argument is limited to a magnitude of
65535. A zero length or a start beyond the string cannot match a nonempty
literal.

Use `$substringBefore(packageFile, '/') = 'web'` to test a leading
directory or `$substringAfter(packageName, '/') = 'core'` to test the
remainder of a scoped name. Both functions split at the first literal
delimiter and keep the entire input if the delimiter is absent. For
example, the second rule also matches the unscoped name `core`. Both
support equality only with a nonempty literal delimiter and result.

Wrap one string comparison, membership test or literal substring test
in `$not(...)` to invert its result. For example,
`$not($contains(packageFile,'vendor/')) and $not(depType in ['devDependencies','peerDependencies'])`
selects other roles outside paths containing `vendor/`. A missing role
still requires metadata. Nested negations, negated platform tests and
negating an entire conjunction or disjunction are unsupported.

Separate conjunctions
with ` or `. AND binds more tightly than OR. The entire array may contain
at most 32 alternatives after splitting on OR. In each conjunction, `manager`,
`datasource`, `packageName`, `packageFile`, `depName`, `depType` and
`currentValue` may appear once. The last field compares the extracted
dependency value before release selection, preserving spelling such as
a leading `v`. It uses the same restricted literal alphabet as other fields. For aliases, `depName` selects the local name while
`packageName` selects the registry package. A required `depType` is
derived from the manifest. An alternative that already matches without it
does not require that extra lookup.

```json
{
  "packageRules": [{
    "matchJsonata": [
      "manager = 'pep621' and depType = 'project.dependencies' and packageName = 'requests'",
      "packageFile = 'Pipfile' and packageName = 'flask'"
    ],
    "groupName": "runtime"
  }]
}
```

For literal membership use `manager in ['npm', 'pipenv']`. Lists contain
one to 32 quoted strings. Each comparison is exact and case-sensitive.
Empty lists, computed members, nested lists and trailing commas are rejected.
The same limits apply to the platform function, with label validation per item.
Lists are parsed once without expanding combinations of conditions.

Expressions are limited to 512 ASCII bytes. Use single or double quotes
around a nonempty literal of letters, digits or characters from `_@./+:-`.
Unsupported fields, operators, escaping and functions fail configuration
validation. The parser builds fixed field comparisons without an evaluator.
The other selectors on the same rule must also match.

Use `$contains(packageFile, 'web/')` to match an exact, case-sensitive
substring of a field. The second argument must be a nonempty quoted literal
from the same alphabet. Regular expressions, field references, nested calls
and additional arguments are rejected. Each field can still occur only once
per conjunction. Matching uses the borrowed field value.

The Renovate helper `$matchRegexOrGlob(packageName, ['@team/*','!@team/private'])`
uses the package selector matcher on one string field. The second argument
accepts one quoted pattern or a list of 1–32 patterns. Positive patterns
are alternatives and exclusions win. Glob matching ignores case. A single
`*` matches all values, while a wildcard within a name stays inside a path
segment. Patterns accept the literal alphabet plus `*`, `?` and an optional
leading `!`. Literal alternatives such as `@team/@(core|cli)` use the same
bounds as `matchFileNames`, with a maximum of 32 combinations per pattern.
Delimited regular expressions can also include anchors, as in
`$matchRegexOrGlob(depType, '/^dev/i')`. Escapes, dynamic patterns and
platform functions are unsupported. The planner compiles the patterns
once per configuration.

The one supported array field is `categories`, derived from the pinned
manager inventory. Use `'js' in categories` for exact membership or
`$matchRegexOrGlob(categories, ['JS','rust'])` for patterns. At least one
category must pass the whole pattern list. An outer `$not` reverses that
result once for the entire array. As with string fields, only one test of
`categories` is allowed per conjunction.

To select a path component, use `$split(packageFile, '/')[0] = 'web'`.
The delimiter and comparison value use the same nonempty literal syntax.
The index is a canonical decimal from −255 through 255. Nonnegative indices
count from zero. Negative indices count back from the end, so
`$split(packageFile, '/')[-1] = 'package.json'` matches both root and nested
manifests. Negative zero and leading zeros are rejected. Delimiters are
matched from left to right even when counting from the end. Equality
compares one borrowed segment and returns false if the index is absent.
Nested calls, dynamic indices, inequality, membership and negation of
this expression are rejected. The chosen field still counts toward the
one-use limit in each conjunction. An npm alias can compare its local
`depName` separately from the registry `packageName`.

Use `$lowercase(depType) = 'devdependencies'` or
`$uppercase(depName) = 'TOOL'` to convert a field before comparison.
The literal keeps its exact case. `$length(packageFile) = 16` counts
Unicode code points. `$count($split(packageFile,'/')) = 2` selects files
one directory below the root. A missing delimiter leaves one component.
Both counts require a decimal integer between 0 and 65535 without leading
zeros. Use `$length(depName) <= 5` to select shorter local names.
Length also accepts `<`, `>` and `>=`. Split counts accept equality only.
Case conversions also accept literal inequality and a single outer `$not`.
These forms use the field and literal restrictions of indexed split.
The length field and bound cannot be computed expressions, and the length
comparison cannot be negated or applied to a platform classification.

Use `sourceUrl = 'https://github.com/example/core'`, literal membership,
or `$matchRegexOrGlob(sourceUrl, ['https://github.com/example/**','!**/legacy'])`
to group by canonical source URL. These comparisons require complete source
metadata and permit grouping effects only. An explicit null source does
not match, even for exclusion-only patterns. Positive string predicates
also work here. For example, `$split(sourceUrl,'/')[-2]='example'` tests
the penultimate URL segment. Negation, inequality and zero split counts
are unsupported because a missing value can change the result. No URL
is fetched.

Source classification supports a grouping comparison such as
`$detectPlatform(sourceUrl) = 'github'`. Labels are `github`, `gitlab`,
`gitea`, `forgejo`, `azure`, `bitbucket` or `bitbucket-server`.
Azure DevOps includes `dev.azure.com` and subdomains of
`visualstudio.com`. Bitbucket Cloud uses the exact hosts `bitbucket.org`
and `bitbucket.com`. Other hostnames containing `bitbucket` receive
the self-hosted label unless Azure's suffix matched first.
This requires the complete, canonical HTTPS source
map used by `matchSourceUrls`. An explicit null source has no label.
The comparison uses the hostname, including Renovate's self-hosted
name heuristics. It cannot establish a trusted origin. Matching rules can
only change group names and slugs. The planner does not fetch URLs,
consult host rules or alter credential scope.

## Python TOML declarations

For supported literal PyPI requirements, use `matchDepTypes` or
`{{depType}}` to separate the following groups.

| Manager | Supported declaration types |
| --- | --- |
| PEP 621 | `project.dependencies`, `project.optional-dependencies`, `dependency-groups` |
| Poetry | `dependencies`, `dev-dependencies`, `extras`, literal group names |
| Pipenv | `packages`, `dev-packages` |

The scanner preserves extras, markers and equality operators while updating
only the version span. The planner holds ambiguous matches,
mixed Poetry and project metadata, and manager-specific source
configuration when the role is needed. Optional runtime packages use
`extras` in Poetry. Optional development packages keep `dev-dependencies`.
For `[tool.poetry.group.qa-tools.dependencies]` the type is `qa-tools`,
including optional packages. The planner borrows the case-sensitive name
from the original TOML key. Bare and quoted names permit 1–64 ASCII
letters, digits, underscores or hyphens. Escapes and the reserved npm
section `packageManager` are outside this subset.
The pinned comparison verifies ten roles across three manifests, a
shared JSONata group with three isolated jobs, patches and replay. These
rules grant no new access to indexes, package installers or lockfiles.

## Maven and NuGet XML declarations

For literal versions in `pom.xml`, the planner derives `matchDepTypes` and
`{{depType}}` from the original element. A dependency with no scope is
`compile`. Other supported scopes are `provided`, `runtime`, `test`,
`system` and `import`. Explicit `optional=true` takes precedence over
scope. Plugins, extensions and dependencies under build or reporting
settings use `build`, including dependencies with an explicit scope.
Parent POM classification requires multi-module resolution. Typed rules
hold those references, ambiguous versions and unsupported scope values.

Literal NuGet `PackageReference`, `PackageVersion`, `GlobalPackageReference`
and `DotNetCliToolReference` declarations in supported project, props and
targets files use `nuget`. This matches the [pinned extractor](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/manager/nuget/extract.ts#L32-L86).
The editor accepts a single literal `Version`, lowercase `version` attribute
or `VersionOverride`. It preserves surrounding whitespace and holds competing
sources, including a property expression next to an explicit version.
Legacy `packages.config` remains outside typed planning. This does not
enable MSBuild evaluation, lock regeneration or custom registry access.
The pinned comparison checks fifteen declarations across three manifests,
including a plugin dependency and six NuGet declarations in one group,
then verifies exact edits and replay.

## Terraform registry declarations

For literal registry sources in `.tf` and `.tofu`, `matchDepTypes` and
`{{depType}}` distinguish `required_provider` from `module`. A provider
declared as `cloud` with source `hashicorp/aws` uses `cloud` for
`matchDepNames`, `ignoreDeps` and `{{depName}}`. The registry source
remains the identity for `matchPackageNames`, metadata lookup and edits.
A module uses its full registry source for both names, independent of
the local module label.

These rules reuse the existing literal scanner. Typed planning rejects
ambiguous declarations, duplicate provider keys and unsupported bindings.
It grants no additional registry access or lockfile permissions.
The pinned comparison checks two provider bindings and a registry module,
then verifies each isolated edit and replans the updated manifest.

## Dockerfile image roles

The last supported registry image in a `FROM`, `COPY --from` or
`RUN --mount=from` instruction has type `final`. Earlier registry images
have type `stage`. The order follows consuming instructions even when a
`FROM` tag is stored in a global `ARG`. The same rules apply to supported
Containerfile names. The first-line frontend image has type `syntax` and
does not participate in stage ordering.

```json
{
  "versioning": "docker",
  "packageRules": [
    {"matchManagers":["dockerfile"],"matchDepTypes":["stage","final","syntax"],"groupName":"docker {{depType}}"}
  ]
}
```

Local stage aliases, numeric copy indices and `scratch` do not create
dependencies. Repeated uses of one image in earlier instructions share one
update. A type lookup rejects a tag with both roles because the editor
cannot split those occurrences. A rule without type selectors or type
templates retains its previous behavior.

See [Dockerfile external image options](providers.md#dockerfile-external-image-options)
for supported copy and mount syntax. A single continuation after `FROM`
or its platform selector is supported. Other continuations, unresolved
arguments and unrecognized `FROM` expressions fail the lookup. The
Dockerfile oracle compares nineteen supported layouts with the pinned
extractor and rules and holds one duplicate identity.

## Go module dependency types

A matching `matchDepTypes` selector or an effective `{{depType}}` group
template requests the original Go declaration type. A module requirement
has type `require`, or `indirect` for the exact `// indirect` marker.
The editable runtime pin has type `toolchain`. The `go` directive remains a
compatibility floor and does not produce an update.

When a Go declaration needs a type, the pinned pre-lookup default disables
indirect requirements. Use an ordered rule to opt specific modules in.

```json
{
  "packageRules": [
    {"matchManagers":["gomod"],"matchDepTypes":["*"],"groupName":"go {{depType}}"},
    {"matchDepTypes":["indirect"],"matchPackageNames":["example.org/tool"],"enabled":true}
  ]
}
```

An update-type or resolved-version condition cannot supply this pre-lookup
opt-in. A later disable wins, and explicit `ignoreDeps` entries still hold.
For compatibility, untyped plans continue treating direct and indirect
requirements alike. A selector scoped to an unrelated manager or package
does not change those defaults.

The supported forms are standalone `require` lines, indented block entries
and exact unannotated toolchains. A simple `tool` directive changes the
initial default for its longest matching module, comparing whole path
components. For example, `tool example.org/project/sub/cmd` selects
`example.org/project/sub` before `example.org/project`. The declaration
remains `indirect` and explicit disables or exclusions still apply. The
planner edits only the versioned requirement, never a tool path.

Single directives and indented tool blocks support at most 4,096 literal
paths, each limited to 1,024 bytes and 64 components. Type lookups reject
unsupported comment layouts. In a file containing tools, every requirement
must be recognized and the only additional directives supported are
`module`, `go` and `toolchain`. The pinned Go type oracle compares seven
update candidates, their initial and final states, three groups and four
edits. Five additional tool cases cover exact paths, nested modules,
blocks and similar prefixes.

## Composer and Deno JSON declarations

For supported Packagist declarations in `composer.json`, `matchDepTypes`
and `{{depType}}` distinguish `require` and `require-dev`. In `deno.json`,
direct npm and JSR import literals have type `imports`. Their lookup keys
retain the original datasource and registry package.

```json
{
  "packageRules": [
    {"matchManagers":["composer"],"matchDepTypes":["require*"],"groupName":"php {{depType}}"},
    {"matchManagers":["deno"],"matchDepTypes":["imports"],"groupName":"deno imports"}
  ]
}
```

The index reads only the original manifest. A type lookup rejects
ambiguous package and requirement pairs, missing or stale declarations,
Composer repository overrides, Deno scopes and external import maps.
Neither lockfile resolution nor registry credentials are inferred from
a section. `scripts/json_types_oracle.py` compares both pinned managers,
six extracted declarations, three groups and five byte-preserving edits.

## Cargo dependency types

`matchDepTypes` recognizes `dependencies`, `dev-dependencies` and
`build-dependencies` at the root and under a target. The shared table
`[workspace.dependencies]` has its own `workspace.dependencies` type.
The planner derives these types from the original Cargo.toml. A renamed
dependency retains its local key for `matchDepNames` and `depName`.
`matchPackageNames`, `packageName` and the release lookup use the crate name.

```json
{
  "extends": [":disableDevDependencies"],
  "packageRules": [
    {"matchManagers":["cargo"],"matchDepTypes":["build-dependencies"],"groupName":"build"},
    {"matchManagers":["cargo"],"matchDepTypes":["workspace.dependencies"],"groupName":"common"}
  ]
}
```

The development preset applies to both Cargo and npm. Later matching
rules may reenable a particular dependency. Identical crate and requirement
pairs in multiple declarations of a file are ambiguous for a type lookup.
Missing manifests, stale declarations and unsupported workspace sections
also fail the lookup. Cargo sections do not enable npm range strategies.
The comparison in `scripts/cargo_types_oracle.py` checks seven declarations,
including a renamed crate, against the pinned extractor and rule evaluator.

## GitHub Actions dependency types

`matchDepTypes` distinguishes action tags, reusable workflows, supported
version inputs, hosted runners and Docker image roles. For example, a workflow can update
tool versions separately from the actions that install them.

```json
{
  "packageRules": [
    {"matchManagers":["github-actions"],"matchDepTypes":["action","workflow"],"groupName":"references"},
    {"matchManagers":["github-actions"],"matchDepTypes":["uses-with"],"groupName":"tools"},
    {"matchManagers":["github-actions"],"matchDepTypes":["github-runner"],"enabled":false}
  ]
}
```

The planner indexes original file contents on demand. A tag referring
to `owner/repo/.github/workflows/name.yml` or its `.yaml` equivalent is a
`workflow`. Other supported action tags, including subdirectory actions,
are `action`. The `uses-with` type covers supported pnpm, Node.js, Python
and Go inputs. Type selectors preserve the existing datasource, lookup
identity and patch boundaries. A disabled dependency needs no release data.

A missing or stale declaration fails the lookup. A file using one repository
and tag as both an action and a reusable workflow cannot apply a type rule
to that combined dependency.

An image in a job container has type `container`, and service images have
type `service`. Both direct values and supported nested image fields use
the same types. A `docker://` step or a Docker action image has type
`docker`. These three roles share a datasource. If a single file uses one
image tag in more than one role, a type rule targeting that dependency
fails before a patch can cross roles. Repetitions in the same role are
edited together.

## npm dependency sections

`matchDepTypes` selects `dependencies`, `devDependencies`,
`optionalDependencies`, `peerDependencies` or `packageManager` in an npm
`package.json`. Scope these rules to the npm manager in mixed projects.

```json
{
  "packageRules": [
    {"matchManagers":["npm"], "matchDepTypes":["devDependencies"], "groupName":"development"},
    {"matchManagers":["npm"], "matchDepTypes":["peerDependencies"], "enabled":false}
  ]
}
```

The planner derives the section from the original manifest using the native
npm extractor. It indexes a manifest once when a type rule matches the
dependency's other file and package selectors. An unsupported manager,
missing manifest, unmatched dependency or ambiguous name and current value
fails the plan. This includes identical pins in multiple sections of one
manifest. Independent manifests may classify the same pin differently.
Library callers supply the original file map to `plan_with_files`. The
existing `plan_with_sources` API has no manifest context and rejects a rule
that needs a dependency type. Tests use glob, exclusion and regular expression
decisions captured from the pinned Renovate `applyPackageRules`.

Two built-in presets disable updates by declaration section:

- `:disableDevDependencies` selects `devDependencies`, `dev-dependencies`
  and `dev`. The available npm manifest index identifies the first spelling.
- `:disablePeerDependencies` selects `peerDependencies`.

For example, this configuration keeps runtime and optional dependencies
eligible, plus one explicitly selected development tool.

```json
{
  "extends": [":disableDevDependencies", ":disablePeerDependencies"],
  "enabledManagers": ["npm"],
  "packageRules": [{"matchPackageNames": ["test-kit"], "enabled": true}]
}
```

Both presets apply to every enabled manager. Only npm and Bun declarations
backed by an unambiguous npm manifest section currently provide the required
metadata. With other managers enabled, an untyped declaration fails the
plan. To keep other managers active, use explicit scoped rules like the
example above this section. Disabled dependencies remain in extraction
results. The offline planner does not require their release data or include
them in patches. This setting does not control network access.

Run `python3 -B scripts/dep_presets_oracle.py CHECKOUT --binary target/debug/renovo`
against the pinned checkout to compare each preset separately, their
combination and local rules re-enabling an aliased development dependency.
Three cases verify the rendered group title and displayed label.

Run `python3 -B scripts/dep_types_oracle.py --binary target/release/renovo`
to compare ten declarations in two npm manifests with the
[pinned grouping reference](../fixtures/dep-types/npm.reference.json).
Both orders of the rules retain the two package manager updates and exclude
the two peer updates. A development selector after the wildcard moves two
updates to their own group. Swapping those rules returns both to the runtime
group. Alias comparisons use the resolved package name and original file.

## Limits

Resolution caps input at 1 MiB including repeated preset sources, 16 levels,
128 expansions, 32 levels of JSON5 nesting and 4,096 package rules. Full Renovate bundles such as
`config:recommended` require additional presets and policy features. Do not
treat this implementation as equivalent to their expanded configurations.
Grouping tracks the title, slug and release variant separately. A rendered label cannot establish ownership of an upstream branch. A plan
with warnings is incomplete and must never authorize stale-branch cleanup.

## Custom regex managers

This example finds `acme/run=v1.0.0` in `tool-versions.txt`. The release map
key is `github-tags:acme/run`. The manager ID for rules and `enabledManagers`
is `custom.regex`.

```json
{
  "customManagers": [
    {
      "customType": "regex",
      "managerFilePatterns": ["tool-versions.txt"],
      "matchStrings": ["(?<vendor>[a-z]+)/(?<tool>[a-z]+)=(?<currentValue>v[0-9.]+)"],
      "depNameTemplate": "{{{vendor}}}/{{{tool}}}",
      "datasourceTemplate": "github-tags",
      "versioningTemplate": "semver"
    }
  ]
}
```

Each expression uses Rust regex syntax and must capture `currentValue`. Supply
`datasource` and either `depName` or `packageName` as named captures or via
their corresponding template options. Templates support literal text and named
capture interpolation only. Both name fields must agree when present. A match
does not grant network access. The offline planner reads its release snapshot.

Independent matches (the `any` strategy) and [bounded recursion](#recursive-custom-regex)
support literal semantic versions. Paired literal Docker templates also
support [complete image tags](providers.md#custom-docker-tags). Edits
preserve the prefix and recheck every dependency and its expected byte span.
A single active regex manager with one
expression declaring `depName` and no name or datasource templates can update
repeated identical pins on separate lines in one edit. The replacement for
repeated pins is limited to 512 bytes. An existing identical target, overlapping
captures, same-line duplicates and other ambiguous edits are held. The
`combination` strategy supports a narrow ordinary split declaration: two to
eight expressions, exactly one disjoint nonempty match per expression, unique
named captures, and a separate expression with one unambiguous `currentValue`
capture. Existing literal/named name and datasource templates and paired
literal Docker versioning still apply. Partial, overlapping, duplicate and
last-wins combination matches are held. Registry URL overrides, digest
replacement and general combination ambiguity remain unsupported.
Bounds per configuration are 32 managers and 64 expressions, with up to 4,096
matches per file.

## Explicit migration

`planner::migrate::migrate` converts a JSON5 configuration to JSON in memory.
It accepts the configuration itself, not a planning snapshot. Review its output
before saving. Output includes supplied fields unchanged where no transformation
applies and may therefore contain sensitive configuration. Do not put it in logs,
public artifacts, or test fixtures. JSON5 comments and formatting are discarded.

The migration handles legacy `packages`, package name and regex selectors with
exclusions, `regexManagers`, custom manager `fileMatch`, selected manager and
datasource aliases, `baseBranches`, release separation flags, and integer
`stabilityDays`. Mixed old and new spellings of the same option are rejected.
A second migration produces the same JSON. No presets are fetched or expanded.
A successful conversion does not imply support for all resulting options in the
offline planner. In particular, release-age checks require timestamped inputs.

### Read-only migration check

Run `renovo migrate-check .github/renovate.json "$(git rev-parse HEAD)"`
in the repository root, or call `planner::migrate::check(path, base)`.
No stdin, temporary index, object write, ref change or checkout is needed.
The response contains only the captured `revision` and `status`.

| Status | Meaning |
| --- | --- |
| `current` | No supported transformation changes any JSON value. |
| `ready` | A validated migration is available for local review. |
| `review_comments` | The annotated file requires manual review. No branch is created. |

Any stale revision, invalid document or unsupported result is an error.
The branch command independently reruns these checks. It proceeds only
when the status is `ready`. The check detects all JSON5 comments, including
generated-file markers. URLs and comment-like sequences inside quoted
strings are data. The in-memory `migrate` command still drops comments.
Neither repository operation processes executable configuration.

### Preserving JSON5 source

For a single top-level rename of `separateMajorReleases` to
`separateMajorMinor`, `separatePatchReleases` to `separateMinorPatch`, or
`packages` to `packageRules`, Renovo tries changing only the literal key.
The complete reparsed candidate must equal the full migration result,
including every rule and value. Quoting, comments, whitespace, line endings
and strings are preserved byte for byte outside that key.

Only the first four literal occurrences of the old spelling are considered,
including those inside comments or strings. An escaped key, a nested rename,
a value conversion, multiple required edits or an exhausted search budget
leaves a commented file for manual review. As a conservative guard, annotated
files containing `generated`, `do not edit` or `do not modify` anywhere
(case-insensitive ASCII) also require review when changes are needed.

### Checked local migration branch

In the root of a trusted local repository, run
`renovo migrate-branch .github/renovate.json "$(git rev-parse HEAD)"`.
The library equivalent is `planner::migrate::create_branch(path, base)`.
The command consumes no stdin. It selects one committed regular UTF-8
blob and writes only the local branch name, commit ID and creation flag
to stdout. The caller chooses the config file and the exact expected HEAD.

- Accepted paths are `.renovaterc`, or the stems `renovate`, `.renovaterc`,
  `.github/renovate` and `.gitlab/renovate` with extensions `.json`,
  `.jsonc` or `.json5`. Embedded configuration in `package.json` is excluded.
- A formatting-only change is rejected. The migrated document must survive
  another migration unchanged and pass the offline planner with an empty
  dependency set and no external preset catalog. Configurations requiring
  unsupported options, such as `baseBranchPatterns`, require manual review.
  No dependency metadata is resolved. This validation cannot prove that
  the resulting rules select the same updates on actual dependencies.
- A single root key rename can preserve the original bytes outside the key.
  Other supported edits require a comment-free document and produce normalized
  JSON with one trailing newline. The input and result must each fit within
  1 MiB. Review formatting, legacy selectors and sensitive values before sharing.
- Git checks the committed original and revision, uses a private index,
  and creates `renovo/<base>/<tree>` locally. A matching existing commit with
  that tree and sole parent is reused. A diverged branch is rejected. The
  command never checks out, pushes, or opens a pull request.

## Offline clock policy

Use `planner::plan_at` with a `TimeContext` from a trusted scheduler or a frozen
test capture. Timestamps are nonnegative Unix seconds. Never derive the clock or
publication dates from repository configuration. An example context is:

```json
{"now":90000,"published":{"npm:foo":{"1.1.0":0,"1.2.0":3600}}}
```

The `published` keys match the release map and the raw release label exactly.

For a supported dependency, a package rule such as
`{"matchManagers":["npm"],"matchCurrentAge":">= 30 days","groupName":"older pins"}`
uses the timestamp for the **current** version under its registry package
identity. Use `<`, `<=`, `>` or `>=` with a duration in seconds through
weeks. Age is signed so a future timestamp remains younger than zero.
A dependency ignored or disabled across all update kinds skips the age
comparison and its lock inspection. A later rule that re-enables even one
kind restores the check unless the dependency is ignored.
The comparison requires a trusted time context. A missing current release
timestamp leaves the rule unmatched. PyPI support covers stable
three-component pins in PEP 621, Pipenv and requirements files under
already normalized package names such as `demo-name`. Mixed case,
underscores, dots and repeated separators require a separate mapping
from local to registry identity and are held.

GitHub Actions can group exact stable `github-tags` releases such as
`v1.2.3` or `1.2.3`. Publication and release labels for that repository
must all use the same prefix as the manifest and have three numeric
components. Renovate can equate floating tags, alternate prefixes and
build variants. The native planner holds these ambiguous inputs instead
of choosing one timestamp. Repeated references reuse the catalog check
within the snapshot. Digest review remains unsupported for this selector.
Go modules use the exact stable `v1.2.3` form with a consistent prefix
throughout each module's release and timestamp metadata. A matching age
selector observes the manager's default hold for indirect requirements.
Pseudo-versions, suffixes and toolchain declarations are unsupported.
Bun uses the npm publication for the exact stable version in the Bun
manifest. Bun ranges remain unsupported for age grouping.
For npm, exact versions use their declared label. A direct caret or tilde
range with a stable three-component floor uses the version from a verified
sibling `package-lock.json` v3 or a root Yarn Classic v1 lock. The
planner checks the full graph once per manifest and retains only direct
range labels. Yarn keys must match the exact root name and range, even
when multiple descriptors share a record. The public Yarn replay compares
14 direct selectors from the pinned manager using synthetic timestamps
on either side of a one-day cutoff.

Root pnpm v9 importers can supply the base version of a direct pin after
the importer matches the manifest, package integrity fields are present
and each complete peer context has a matching snapshot. Deeper transitive
metadata stays opaque. The two public pnpm comparisons cover 15 direct
ranges in total, including mixed runtime and development declarations.
A shared pnpm v9 lock can provide separate installed labels for up to
64 importers in one unambiguous workspace. Every importer must match
its own manifest. The read-only comparison uses the pinned manager to
load two different versions of the same declared range and evaluates
eight grouping decisions around a one-day boundary. The fixtures are
synthetic. They cover the lock lookup and rule application separately
from registry fetch and branch creation. Shared resolution remains
disabled. Missing, stale and competing lockfiles fail this check. This only selects the timestamp for
grouping and grants no lockfile edit authority. Other ranges and managers
require additional resolution context and fail when targeted by this selector.
Only group names and slugs can be changed by these rules. The pinned
comparison checks 20 combinations including exact cutoffs, missing dates
and a future timestamp.

Candidate filtering uses the timestamp for each proposed version.
`minimumReleaseAge` and `minimumReleaseAgeBuffer` accept a nonnegative integer
and a unit from seconds through weeks. Compact forms such as `7days`, `7d`,
`24hr`, `2h`, `30mins`, `5m`, `120s` and `1w` work alongside spaced forms.
Fractional values and combined units are rejected. The effective threshold is their sum
when the age is positive. A buffer alone never activates the gate.
The threshold is inclusive. Eligible releases without timestamps withhold the
affected group and produce a warning. Younger releases are filtered before
selecting the highest remaining version. Neither the host clock nor the network
is consulted.

**Default difference.** Renovo keeps its existing zero buffer when omitted.
The pinned Renovate defaults to 30 minutes. To reproduce the latter threshold
for a one-day minimum, set both fields explicitly. Eligibility starts at
88,200 seconds after publication.

```json
{"minimumReleaseAge":"1 day","minimumReleaseAgeBuffer":"30 minutes","minimumReleaseAgeBehaviour":"timestamp-required"}
```

For a standalone configuration, opt in during conversion:

```sh
renovo migrate --renovate-age-buffer < renovate.json5 > converted.json
```

This stdin-only option performs the usual legacy renames, validates the
result against supported offline configuration, then adds the 30-minute
root buffer if any root, update type or package rule declares a positive
minimum age. It preserves explicit buffers, including zero and `null`.
With `stabilityDays: 1` the first eligible second moves from 86,400 to
88,200. A scoped five-minute override still takes effect at 86,700.
No buffer is inserted when all ages are absent, zero or cleared.

The library equivalent is `planner::migrate::migrate_with_renovate_age_buffer`.
Unsupported presets, malformed options and potentially overflowing age
and buffer combinations are rejected. The overflow check uses the largest
declared age and buffer without assuming that selectors are disjoint.
Use a separate destination and review the normalized JSON, which can
contain private values and drops JSON5 comments. The flag leaves the
ordinary planner, unflagged migration and repository migration commands
unchanged. For layered deployments, pass the 30-minute buffer as the
lowest-precedence layer instead of adding it to a shared child config.

Run `python3 -B scripts/age_migration_oracle.py RENOVATE_ROOT --binary target/release/renovo`
with the prepared pinned checkout to compare 69 eligibility decisions across
major, minor, patch, digest and pinDigest updates. The comparison also checks
that ordinary conversion retains the original zero-buffer behavior.

Root settings are overridden per field by `major`, `minor` or `patch`, then
by matching package rules in order. Explicit `null` clears the corresponding
age or buffer. Invalid durations and overflow are rejected. Explicit
read-only `plan` accepts root `timestamp-optional` only for exact stable,
unaliased npm production or development declarations. Every supplied
`package.json` is checked, including dependencies omitted by extraction.
`optionalDependencies` and `peerDependencies` must be absent or empty objects.
A missing release timestamp clears the age wait in that mode.
A known timestamp still enforces the age cutoff, and a positive age
requires trusted time context. JSON5 Unicode escapes in the root key or
value are decoded before validation. Duplicate decoded keys, preset-only
optional behaviour and scoped behaviour overrides are rejected. Range
declarations, aliases and mixed managers are outside this mode.

The pinned comparison matches twelve decisions in each timestamp mode
and counts two intentional differences between modes for undated releases
with a positive age threshold. The optional setting remains unsupported in
migration, plan evidence, patch generation and digest verification. These checks apply to planned
manifest releases. Renovo does not infer age rules from package manager
settings or propagate them to external lockfile commands.

Tests use thresholds captured from the pinned `resolveUpdateTypeConfig` and
`calculateMinimumReleaseAgeMs` helpers for major, minor and patch updates.
They check the exact cutoff and the preceding second for each positive age.

### Manager schedules

A manager can set its own update window. The planner starts with the
root schedule, then applies the manager schedule, the update type and
finally matching package rules in order. Each matching schedule replaces
the previous window. Omit a manager schedule to inherit the root.
Within a manager block, `null`, `[]` and `"at any time"` clear that
window. The root and update-type fields still reject `null`.

```json
{
  "timezone": "UTC",
  "schedule": ["* 0 * * MON"],
  "npm": {"schedule": ["* 1 * * MON"]},
  "packageRules": [
    {"matchManagers": ["npm"], "matchUpdateTypes": ["patch"], "schedule": ["* 2 * * MON"]}
  ]
}
```

On Monday, Cargo inherits the midnight hour. npm minor and major updates
use the 01:00 hour, and npm patches use the 02:00 hour. Supply a trusted
clock for a restricted window. An allowed window does not bypass version
selection, minimum release age or the approval requirements for a write.

A manager can override the root `timezone` for its effective window.
For example, with root UTC and schedule `* 9 * * MON`, adding
`"npm": {"timezone": "Asia/Tokyo"}` lets npm run at 00:00 UTC on
Monday while Cargo waits until 09:00 UTC. The same manager clock applies
when a patch or package rule replaces the schedule. A Tokyo midnight window on Monday starts at 15:00 UTC on Sunday.
Both managers use the same trusted timestamp. A manager override
only needs a regional clock when an enabled schedule has a window.
An explicit wildcard cron still requires a valid instant. Release age is an elapsed duration.

The specialized npm, Yarn and pnpm development pin previews have no
trusted clock. They reject manager schedules, path filters, exclusions
and disabled npm configuration. They still accept the reviewed
`npm.rangeStrategy` override.

The [manager schedule comparison](../scripts/manager_schedule_oracle.py)
uses declarations from the pinned public Pi and Lunox manifests with
synthetic policies and proposed patches. It checks 16 profiles at 29 UTC
instants. The 928 manager decisions include Tokyo's Monday while UTC
is still Sunday, the New York spring gap and both occurrences of the
repeated hour in autumn.

`schedule` accepts one schedule string or an array (OR). The examples
below use the default UTC clock. A schedule can use five-field cron
or one of the text forms below.
The minute must be `*`. Use lists, inclusive ranges, and steps on ranges or
wildcards. Step sizes are at most 24 hours, 31 days, 12 months or seven
weekdays. Day-of-month and day-of-week are both required if constrained.
Sunday is 0 or 7. Month and weekday fields also accept three-letter names
without case sensitivity. A day-of-month list may include `L` for the
last day of the month, as in `* 1 1,15,L * MON-FRI`. Each weekday or
weekday range accepts `#1` through `#5` or `#L` for its occurrence within
the month. The final occurrence also accepts a bare suffix, so `FRIL`,
`5L` and `Fri#l` select the same dates. The marker `L` is case-insensitive
in both day fields. A range such as `MON-FRIL` selects each weekday's
last occurrence independently. An occurrence suffix may follow a step,
as in `MON-FRI/2L` for the final Monday, Wednesday and Friday, or `*/2#3`
for the third Sunday, Tuesday, Thursday and Saturday. A comma combines these
alternatives. For example,
`* 1 * * MON#1,MON#3,FRI#L` selects the first and third Mondays and the
last Friday during the 01:00 hour. The expressions `* 1 1-7 FEB MON`
and `* 1 * FEB MON#1` both select the first Monday in February during the
01:00 UTC hour. `* 1 * * FRI#L` selects the last Friday of each month.
The calendar tests use matching dates from the pinned Renovate
`cronMatches` function across February 2024.

Use `15W` for the weekday nearest the 15th, or `LW` for the last
weekday of the month. A Saturday moves to Friday, and a Sunday moves
to Monday, except that the resulting date must stay in the same month.
For example, `1W` selects June 3 in 2024 and `LW` selects June 28.
Missing dates are skipped, so `31W` cannot match June. The marker
accepts either case and may appear in lists such as `1W,15W,LW`.
Day-of-week filters apply to the resulting date. Ranges and steps
cannot take this suffix.

The text parser accepts these forms with lowercase keywords and single spaces.

- `monthly` and `every month` mean before 05:00 UTC on the first day.
  The separate `schedule:monthly` preset ends at 04:00 UTC.
- `every weekday`, `every weekend`, `on monday`, `on mondays`,
  `every monday` and `on the first day of the month` select whole days.
  All seven full weekday names work.
- `on friday and saturday` selects both days. The `on` form accepts
  one to seven weekday names separated by `and` or commas, including
  `after 9pm on Fridays and Saturdays`, `on mon, wed, fri` and
  `on Mondays, Wednesdays and Fridays`. A comma can have one following
  space. Reject a trailing comma or a comma immediately before `and`.
  Names are case-insensitive.
  Full names may be plural. Short names are `mon`, `tue`, `tues`, `wed`,
  `thu`, `thur`, `thurs`, `fri`, `sat` and `sun`.
- `on Monday through Friday`, `on mon to fri` and `on Mon-Fri` select the inclusive
  range. Sunday is the first day of the week. Use a list such as
  `on Friday and Saturday and Sunday` instead of a descending span
  such as `on Friday to Sunday`, which Renovo rejects.
- `on the 31st day of the month` skips shorter months. Use one or two
  ordinal numbers from `1st` to `31st` with the correct English suffix,
  as in `before 4am on the 1st and 15th day of the month`.
- `every 3 months on the first day of the month` selects January 1,
  April 1, July 1 and October 1 for the entire day. Omitting
  `on the first day of the month` selects the entire matching months.
  Intervals from 2 through 12 restart in January each year, so
  `every 5 months` selects January, June and November every year.
  An optional hour window can precede either form.
- `after 9am and before 5pm every weekday` includes 09:00 and excludes
  17:00. Either bound may be omitted. Use 1 through 12 with `am` or
  `pm` and optional `:00`, or 0 through 23 with mandatory `:00`.
  Single-digit hours may include a leading zero. For example,
  `after 22:00 and before 05:00 on Monday through Friday` selects
  weekday nights and mornings. A time window may omit its day selector.
- A weekday list or span, `every weekday` or `every weekend` can
  precede the time window. For example, `on fri, sat before 5am`
  and `every weekday after 10pm and before 5am` use the same local
  day selectors as their time-first equivalents.
- `after 10pm and before 5am on friday` selects Friday 00:00–04:59 and
  Friday 22:00–23:59. Both parts use the same day selector. To include
  Saturday morning instead, use two explicit schedules.

An exact time such as `at 5am on friday` or `on fri at 5am` matches
only at 05:00:00 local time. The time must be on the hour and include
a calendar selector. A weekday list or span, `every weekday` or
`every weekend` can come before or after the time. Put the time first
for a named `every` day, ordinal day or month interval, as in
`at 5am every friday` or `at 1am every 3 months on the first day of the month`.
A scheduler polling a second later will miss the window. Use
`* 5 * * FRI` for the entire hour.

The pinned migration changes `on the last day of the month` to the first
day. Renovo rejects this phrase. Use `* * L * *` for the actual last day.

Calendar tests replay the first and last second of each hour of January
1–7, 2024 against observations from the pinned Renovate `migrateConfig`
and `isScheduledNow` functions. Unsupported expressions invalidate the
configuration even when another item in the array matches.

For a reproducible offline comparison, run
`python3 -B scripts/schedule_oracle.py --binary target/release/renovo`.
The [UTC reference](../fixtures/schedules/utc.reference.json) records
one bit per instant for each schedule, with `1` indicating that Renovate
would allow the update. The harness checks 24 expressions at 24 instants
using one synthetic npm dependency per expression and a single planner
call per instant. It checks 576 decisions, including overnight windows,
weekday boundaries, leap day and named cron ordinals. Unexpected warnings,
duplicate updates and mismatched releases fail the comparison. To refresh
the evidence, use `--capture` with a prepared pinned Renovate source tree
and compare its output with the checked-in JSON before replaying it.

The additional command
`python3 -B scripts/extra_schedule_oracle.py RENOVATE_ROOT --binary target/release/renovo`
uses that prepared checkout directly. It compares 128 weekday-list, weekday-span,
exact-time, 24-hour, ordinal-day, mixed cron and month-interval expressions at
150 UTC instants, including adjacent seconds, every date of leap February,
month boundaries on weekends and the year boundary. The 19,200
decisions use the pinned migration and
schedule functions with a fixed clock.

An empty list or a sole `at any time` value removes the schedule constraint.
Other natural-language schedules are unsupported. Later matching rules
may override the schedule and age threshold.

A `major`, `minor` or `patch` schedule replaces the root schedule for that
kind before matching rule overrides. Renovo filters candidates before
choosing a version, including when `separateMajorMinor` is false. A closed
major window cannot promote a major over an eligible patch.
The reference lane compares groups with a common update window against
Renovate's resolved schedule. For mixed windows, Renovate evaluates a
branch schedule based on its first upgrade. Renovo checks each kind
independently. A two-member group with `minimumGroupSize: 2` stays on hold
if one member is outside its window. With a minimum of one the eligible
member can proceed alone.
A missing clock when time gates are active returns an error. An empty plan
outside the window must not be interpreted as permission to close active PRs.

### Fixed-offset time zones

Set the root `timezone` option or use `:timezone(Etc/GMT-9)`. The IANA
`Etc/GMT` names use **inverted signs**. For example, `Etc/GMT-9` means
UTC+09:00 and `Etc/GMT+5` means UTC−05:00. The accepted names are
`UTC`, `Etc/UTC`, `Etc/GMT`, `Etc/GMT0`, `Etc/GMT+0` through
`Etc/GMT+12` and `Etc/GMT-0` through `Etc/GMT-14`. Use unpadded integers.
These offsets are constant year-round. For daylight saving or fractional
offsets, select a [regional name](#regional-time-zones).

Only calendar evaluation shifts. The planner and digest review apply
weekday, day of month and time windows after converting the trusted Unix
timestamp. For example, 15:00 UTC on February 29, 2024 is midnight on
Friday, March 1 in `Etc/GMT-9`. Release age always measures elapsed seconds.

Run `python3 -B scripts/fixed_zone_oracle.py RENOVATE_ROOT --binary target/release/renovo`
with a prepared pinned checkout. It compares all 32 names, alternating root
and preset forms, across six instants and 30 cron and text windows.

### Regional time zones

`timezone: "America/New_York"` and `extends: [":timezone(Asia/Tokyo)"]`
use the embedded IANA database. The planner accepts 489 case-sensitive
names and links under Africa, America, Antarctica, Arctic, Asia, Atlantic,
Australia, Europe, Indian and Pacific. Use the exact IANA spelling, including
underscores. Other aliases such as `US/Eastern` and abbreviations like
`EST` are rejected. The regional clock accepts Unix seconds from 0 through
4,102,444,799 (1970–2099 UTC). Invalid zones and out-of-range regional
instants fail validation without falling back to UTC.

The trusted instant determines the offset. No untrusted local date is
converted into a timestamp. In New York the local 02:00 hour on March 10,
2024 never occurs, so `* 2 * * SUN` cannot match that date. On November 3,
2024 both occurrences of 01:30 qualify for `* 1 * * SUN`. This evaluates
eligibility only. The supervisor still handles idempotency.

`tzdb_data` 0.2.7 embeds IANA 2026f and `tz-rs` 0.7.3 resolves the offset.
Neither needs a host zone database or the current machine's time zone.
Time zone rules may change after a release. Update both lockfiles and
review the [dependency inventory](../fixtures/dependency-licenses.json)
and boundary tests when refreshing the database. Renovate uses Node's
time zone data, which may have a different revision. The comparison here
covers selected historical transitions and does not predict future changes.

Run `python3 -B scripts/fixed_zone_oracle.py RENOVATE_ROOT --regional --binary target/release/renovo`
to check 7,800 decisions across 16 regions and 200 pairs of zones and
instants. The 39 schedules include Sunday 01:00, 02:00 and 03:00
exact-second checks. The corpus covers the half-hour transition on Lord
Howe Island and midnight in Kathmandu. Rust tests separately exercise
the first and last supported instant in every included region.

Eight additional plans check two npm workspace members during repeated
hours in New York and Berlin. A release published at the first occurrence
must wait one real hour. The second occurrence qualifies and a second
later the exact-time window has closed. The reference combines Renovate's
schedule and release-age helpers with the same synthetic clock and an
explicitly disabled age buffer. Renovo must plan the two updates together
only at that second occurrence.

## Group identity and manager boundaries

By default the planner uses the package lookup key as the title. Two managers
using the same datasource and package can share a proposal. Every manifest
and manager keeps its own update record and still passes through normal job
partitioning. A common `groupName` can also combine multiple datasources.

For explicit partitions, set `groupSlug` with a nonempty `groupName` at the
root, in update-type settings, or in a matching package rule. For example:

```json
{"groupName":"Tooling","groupSlug":"{{manager}}","separateMajorMinor":true}
```

The npm and Bun managers now produce distinct labels such as
`Tooling [npm]` and `Tooling [bun]`. Major upgrades add ` (major)` and
separate major lines add a version suffix such as ` 2.x`. Pass the full
reported label to the patch or branch command. Without an explicit slug,
existing labels are unchanged. A later rule with a fresh title and no
slug clears an inherited slug. The opt-in [recommended grouping projection](#recommended-group-override-identity)
has additional identity rules.

With `separateMajorMinor: false` on every effective update type, each
declaration selects one latest eligible release. For example, a dependency
at `1.0.0` with releases `1.0.1`, `1.2.0` and `2.0.0` selects `2.0.0` even
when `separateMultipleMinor` and `separateMinorPatch` are enabled and the
group name contains `{{updateType}}`. The winning release determines the
label and series. If major updates are disabled or outside their schedule,
the same example selects `1.2.0`. Mixed separation policies retain their
independent groups. The [group comparison](../scripts/group_case_oracle.py)
compares 24 combined cases and one split case with the pinned
`groupReleasesIntoBuckets` implementation.

Slugs use the same bounded template fields as group names. The rendered
value must contain 1 to 128 lowercase ASCII letters, digits and single
internal hyphens. Invalid or conflicting slugs fail planning. The planner
keeps the title, slug and split variant separate until rendering. If distinct
proposals render the same final label, planning fails. In particular a
literal `Tooling [npm]` cannot silently merge with that generated title.
Group labels never supply a Git ref or grant permission to publish.

The pinned Renovate `generateBranchName` probe checked npm, Bun and
Dockerfile candidates with shared, absent and manager-specific slugs.
Its two major lines, minor line and patch branch form four partitions
under a shared identity and twelve under a manager-specific identity.
Renovo retains these partitions while using its own display labels and
content-addressed local Git refs. It does not emulate arbitrary slug
sanitization, branch prefixes or user-defined Git ref templates.

### Optional singleton display labels

Set the boolean `groupSingleUpdates` to include a nullable `display_group_name`
in each CLI plan group. Omit the option to keep the
existing output unchanged. The `name` field always identifies the proposal
for patch selection, job grouping and approvals. Never use a display label
to select a proposal.

- With `false`, a single dependency and target has a null display label,
  even when the same update occurs in several files. Multiple dependency
  names or target values make the group label visible.
- With `true`, a named group keeps its rendered title even for one update.
  Neither the slug nor the version suffix is part of the display label.
  Ungrouped updates still have a null display label.

The root value defaults to false. A manager can override that value, and
`major`, `minor` or `patch` can override the manager. Matching package rules
apply last in declaration order. A rule can select the winning update type.

```json
{"groupName":"Tools","packageRules":[{"matchUpdateTypes":["major"],"groupSingleUpdates":true}]}
```

Here a singleton major update keeps its label. Other singletons default to
hidden. If the same dependency and target occur in several files under
different visibility rules, Renovo uses the first declaration in canonical
file order. Upstream iteration order can differ for repeated declarations.

When projected rules combine different rendered titles, the first
dependency by name supplies the display title. Renovo breaks equal-name
ties by title. For example, `manager-updatetype` remains the proposal ID
for the mixed npm and Composer projection, while its displayed title is
`npm minor`. Two proposals can show identical titles and still require
different selection keys.

Library callers can use `planner::plan_report_with_files`. Its optional
`display_names` map contains only visible labels keyed by stable proposal
name. The existing `plan_with_files` API returns the same groups and
warnings without the presentation map.

The pinned Yarn Classic and Bun comparisons check both modes on two
exact-pin singleton branches and one paired branch per manager. These
checks cover display names only. Shared-variable overrides, commit-message
templates and arbitrary upstream ordering are outside this scope.
For ranges, Renovo compares the proposed manifest values, which can
differ from Renovate's resolved target versions.

## Package selector presets and templates

Package rules can inherit offline presets with their own `extends`. The same
cycle and expansion limits apply to the repository and all inherited rules
together. A rule can inherit selectors such as `packages:react`,
`packages:angularJs`, `packages:atlaskit`, `packages:eslint`,
`packages:stylelint` or `packages:vite`. A repository preset containing
another `packageRules` array is invalid inside a rule. Selector presets can
also be grouped with the two-argument form `:group(packages:eslint,Lint)`.
Arguments cannot contain a comma. The catalog audit checks all 21 pinned
`packages:` selectors before expansion. For example, `packages:test` inherits
`packages:unitTest`, so ignoring the latter removes both JavaScript and PHP
test selectors from that path. A filtered rule still needs a selector.

Additional built-in grouping presets include `group:atlaskit`,
`group:stylelint`, `group:vite`, `group:puppeteer`, `group:react` and
`group:jestPlusTypes`. The last two select the corresponding type packages.
The Jest preset matches digest, patch, minor and major updates.
The full React and Jest monorepo groups require additional source metadata.

`matchCategories` accepts the same patterns as `matchManagers`. At least one
category of the manager must satisfy the entire pattern list. Managers with
no recorded category cannot satisfy this selector. The mapping is pinned
to the [upstream inventory](upstream.md) and must be refreshed on upstream
changes. A category entry does not imply extraction support for that manager.

```json
{
  "extends": ["group:vite", ":group(packages:eslint,Lint)"],
  "packageRules": [{
    "extends": ["packages:react"],
    "matchCategories": ["js"],
    "groupName": "{{parentDir}} React {{updateType}}"
  }]
}
```

Both double and triple braces interpolate raw text once. Supported fields
are `manager`, `datasource`, `depType`, `depName`, `depNameSanitized`, `packageName`, `currentValue`,
`updateType`, `isMajor`, `isMinor`, `isPatch`, `isPinDigest`, `packageFile`,
`packageFileDir` and `parentDir`. For
`clients/web/package.json`, the directory is `clients/web` and the parent
is `web`. Both are empty at the repository root. Expansion is bounded to
4 KiB. Group labels remain untrusted data. Missing lookups withhold other
updates sharing the same rendered group. Distinct rendered labels select
candidates independently unless all effective update types have
`separateMajorMinor: false`. In that case the latest eligible release
determines the label for each declaration.

For a single update type, Renovate sets only the matching flag. For
example, `Updates (breaking={{isMajor}})` expands to
`Updates (breaking=true)` on a major update and `Updates (breaking=)`
on a minor update. Inactive flags expand to empty text. Text helpers
on flags are rejected. An explicit slug must still be valid after expansion.

Single-line group names and slugs accept `{{#if isMajor}}breaking{{else}}safe{{/if}}`
and `{{#unless isPatch}}review{{/unless}}`. Both helpers take exactly one
of the four update flags or a supported predicate, with optional `{{else}}`.
A first digest pin sets `isPinDigest`. Refreshing an existing digest leaves
all four flags unset. Nesting is limited to eight blocks, with
at most 64 tags per template. The parser checks expressions in both
arms and assigns each part a mask of applicable update types. Rendering
only expands the selected parts. Multiline blocks, escaped delimiters,
arbitrary expressions and alternative helpers fail during configuration
loading. Existing dependency metadata requirements still apply to both arms.

Supported predicates are `(or isMinor isPatch)`, `(and isMajor isMinor)` and
`(equals updateType 'major')`. The first two combine two to four flags.
Equality takes `updateType` and a single- or double-quoted value in either
order. Values are `major`, `minor`, `patch`, `digest` and `pinDigest`.
Renovo plans one update type at a time. Different flags therefore cannot
both be true on one update. Parenthesized predicates cannot be nested.
Directory fields can also be tested directly. The template
`{{#if parentDir}}{{parentDir}}{{else}}root{{/if}}` gives `root` for
`package.json` and `ui` for `apps/ui/package.json`. Use `packageFileDir`
for the full relative directory. Both fields are false at the repository
root. The branch comparison exercises both layouts.

Text predicates accept a field and a quoted literal. For example,
`{{#if (equals manager 'npm')}}node{{else}}other{{/if}}` chooses a manager
label and `{{#unless (containsString depName '@team/')}}public{{/unless}}`
checks the local dependency name. Use `packageName` to inspect the registry
identity. The expression `{{#if (equals depType 'devDependencies')}}dev{{else}}other{{/if}}`
partitions npm declarations by section. A comparison in either a group name
or slug requires the same manifest metadata as `{{depType}}`. Missing
metadata fails planning instead of selecting a fallback branch.
A literal split also supports exact segment membership. For example,
`{{#if (includes (split packageFileDir '/') 'ui')}}frontend{{else}}other{{/if}}`
selects `apps/ui` and excludes `apps/ui-kit`. Matching is case sensitive
and preserves empty components. The separator follows the same nonempty
literal grammar as the indexed split helper. The renderer compares
borrowed segments until the first match without building an array.

Other supported fields are `datasource`, `packageFile`,
`packageFileDir`, `parentDir` and `currentValue`. Both operations are case
sensitive. Equality also accepts the literal first. Literals allow up to
128 ASCII letters, digits or characters from `-_@/:.`. A template can
contain four distinct text comparisons. Repeated tests reuse their result.
For slugs, the parser checks all truth combinations before rendering and
validates the selected output again with its actual values.

The helper probe compares ten name, slug and singleton visibility cases
with pinned title and branch data across major, minor and patch releases
and four npm declaration sections.

The `lowercase` and `uppercase` helpers accept one field with an ASCII
value. For example, `{{lowercase parentDir}} {{uppercase manager}}`
gives both `clients/Api/package.json` and `clients/API/package.json`
the label `api NPM` for npm updates. Only the interpolated value changes.
Explicit slugs still require canonical output. Unsupported helpers, unknown
fields, arbitrary nested expressions and non-ASCII case conversions
fail planning.

The `encodeURIComponent` and `encodeBase64` helpers accept one string
field and append to the output under the same 4 KiB limit.
For `@org/kit`, `{{encodeURIComponent packageName}}` produces
`%40org%2Fkit` and `{{encodeBase64 packageName}}` produces `QG9yZy9raXQ=`.
These operations encode UTF-8 bytes and do not redact secrets or confer
trust. Decoding and nested helper calls are unsupported. Explicit slugs
must remain canonical even when the encoded value contains punctuation.

A supported subexpression is `{{lookup (split packageFileDir '/') 0}}`.
For `app/front-admin/package.json`, this returns `app` and
`{{lookup (split parentDir '-') 1}}` returns `admin`. The split accepts a
single supported field, a quoted literal separator of 1–128 ASCII bytes
(letters, digits, spaces, `/`, `_`, `-`, `@`, `:` or `.`) and a zero-based
decimal index from 0 to 255. Leading zeros, dynamic keys and property
access are rejected. An absent segment expands to empty text, so use a
literal prefix or suffix if a segment might be missing. The renderer
borrows one segment and never builds a list of the other segments.

A conditional can compare one segment to a quoted literal, as in
`{{#if (equals (lookup (split packageName '-') 1) 'ui')}}client{{else}}other{{/if}}`.
A missing segment differs from an empty one. At index one, `api--ui`
has an empty segment whereas `api` has no segment. Only the former
matches an empty string. The same constant index and literal restrictions
apply inside a conditional.

A single case helper may wrap the complete constant-index lookup.
For example, `{{lowercase (lookup (split packageName '-') 1)}}` maps
`Api-Core` and `Db-CORE` to the label `core` while preserving both
original lookup keys. Only the selected segment undergoes ASCII case
conversion. Missing segments render as empty strings. Fields, separators,
indices and output limits follow the rules above. Recursive expressions
and computed keys remain unsupported.

`{{replace 'core-' '' depName}}` removes every literal `core-` from a
dependency name. The search string must be nonempty. Both quoted strings
allow ASCII letters, digits, spaces, `/`, `_`, `-`, `@` and `:` up to
128 bytes each. The replacement also accepts periods. A leading `^` or
trailing `$` on the search string limits the match to a prefix or suffix.
Together they select an exact match. The fixed expression
`{{replace '^@[^/]+/' '' packageName}}` removes a nonempty leading npm
scope. For example, `@first/widget` and `@second/widget` can then share a
group named `widget`. Other patterns, escapes and substitution tokens such
as `$1` are unsupported. Input and rendered
labels are limited to 4 KiB. The [helper comparison](../scripts/group_case_oracle.py)
checks 28 group titles and their 38 updates against pinned Renovate.

One case helper can also wrap a replacement. For example,
`Ui {{lowercase (replace '^@[^/]+/' '' depName)}}` maps both
`@left/Box` and `@right/BOX` to `Ui box`. Renovo matches first, then
changes ASCII case in the new segment of the output buffer. Prefixes
remain unchanged. A non-ASCII result in that segment rejects the plan.

With the original npm manifest, `depName` uses the local declaration
key and `packageName` uses the registry package. For the declaration
`"test-alias": "npm:test-kit@1.0.0"`, the template
`{{depName}} {{packageName}}` yields `test-alias test-kit`. The job and
release key still identify `test-kit`. Library calls without manifest
context have only the registry name for both fields.

`{{depType}}` uses the same section lookup as `matchDepTypes`. For example,
`groupName: "Updates for {{depType}}"` partitions npm runtime and development
declarations. An explicit `groupSlug: "section-{{lowercase depType}}"`
also works with canonical rendered values. Effective templates need an
unambiguous original declaration, including the source file for npm,
Cargo or GitHub Actions. A template on an unrelated or overridden rule
does not trigger a lookup. Standalone library calls without the necessary
source context fail instead of merging updates under a blank label.
The [partition comparison](../scripts/empty_groups_oracle.py) checks
seven mixed npm template cases, six preset exclusions and 21 reset cases using the pinned
Renovate extractor and branch builder.

The `depNameSanitized` field starts with the value of `depName`.
It removes a leading `@types/` or `@`, lowercases ASCII letters and
converts slash and colon separators to hyphens. Input after the prefix
must contain letters, digits, dots or underscores separated by single
internal slashes, colons or hyphens. URLs, variable expressions, repeated
separators and other forms fail planning. The group slug still has to pass
the stricter slug grammar. For example, `Tools {{depNameSanitized}}`
groups `react` with `@types/react`. The field does not generate Git refs.

Schedule presets include `schedule:daily`, `schedule:earlyMondays`,
`schedule:weekly`, `schedule:monthly`, `schedule:quarterly`,
`schedule:yearly`, `schedule:officeHours`, `schedule:nonOfficeHours`,
`schedule:weekdays` and `schedule:weekends`. The `:timezone(...)` preset
accepts [fixed-offset](#fixed-offset-time-zones) and
[regional](#regional-time-zones) names. Active time windows
require a trusted clock. An empty list or a sole `at any time` value
removes the schedule constraint.

## Numeric release lines

For npm and Bun manifests using the npm datasource, explicit
`versioning: "npm"` selects automatic range handling by default. Scope
it with `matchManagers` in mixed projects. Explicit range strategies
retain precedence. The supported release inventory consists of canonical
stable three-component versions with each decimal component at most
9,007,199,254,740,991. Tags, build suffixes, prereleases and noncanonical
numbers do not participate. Use the full file-aware planner to resolve
peer roles. A compatible release may require no manifest edit. The npm
range oracle compares explicit mode with the same 13 reviewed default
cases, excluding lock-only changes from manifest expectations.

### Exact literal versioning

Select explicit `versioning: "exact"` at the root or in a pre-lookup package
rule to keep the extracted current value unchanged. The pinned exact
comparator uses literal equality and never reports one version as greater
than another. Native planning must therefore not apply numeric parsing or
a manager's fallback version ranking to the selected declaration.

A nonempty usable release catalog is still required. An absent or empty
catalog withholds completeness and blocks affected groups; it cannot imply
that an existing PR is obsolete. A nonempty catalog need not contain the
current literal: the fixed Renovate lookup likewise proposes no ordinary
update in that case. Numeric current-version constraints, current-age
selectors, allowed-version constraints and range strategy on exact inputs
remain conservatively unsupported. Exact mode does not enable new manifest
grammar, digest operations or a different public lookup route.

The independent [exact comparator oracle](../scripts/exact_versioning_oracle.py)
exercises the pinned lookup pipeline with nine synthetic observations. The
native replay covers eight already extractable npm current values, including
range-like and prerelease spellings, plus an incomplete-catalog control. The
opaque nonnumeric upstream observation does not imply support for extracting
npm dist-tags.

### Same-major literal versioning

Explicit `versioning: "same-major"` currently supports stable canonical
three-component npm literals and homogeneous optionally `v`-prefixed
release catalogs, within the upstream JavaScript safe-integer bounds. The
pinned comparator selects same-major releases as satisfying the declared
line but reports a newer manifest candidate only for a higher major, and
reports no advancement for a declared major zero. A complete nonempty
catalog with only same-major values can therefore produce no update; an
empty catalog produces an incomplete warning. The selected higher-major
candidate must remain an observed catalog value, not a guessed tag.

The bounded mode rejects partial or noncanonical numbers, prereleases,
additional prefixes, mixed tag spellings, numeric range strategy and
current-version or age selectors. Those inputs require the broader
coercion and current-base semantics before they can be supported. It does
not automatically change the default mode, digest policy, Bun lock
resolution or metadata authority. See the [pinned lookup and CLI oracle](../scripts/same_major_oracle.py).

### Staged reviewed Node locked pin

The explicit local extension `versioning: "node-locked-pin"` with
`rangeStrategy: "pin"` is a read-only preview of the candidate/group
selection **after** a reviewed direct npm lock has established the
virtual exact current pin. It is restricted to a literal local rule for
npm `@types/node` development ranges and does not accept the full
best-practices policy or ordinary upstream `node` mode. See
[scope and fixed source controls](node-locked-pin.md).

### Explicit stable literal ecosystem comparators

The `helm` and `hashicorp` names currently select the independently
compared stable canonical three-component chart and Terraform provider
literals. They require the corresponding Helm v3 manager/datasource or
Terraform provider datasource and preserve the observed exact minor and
major winners. Explicit `nuget` matches the pinned default lower-bound
lookup for a literal bare minimum in a reviewed **unlocked** `.csproj`:
increasing catalog versions alone do not imply a manifest rewrite. It
checks the same lock ownership guard, and holds any lock setting or
matching lock rather than assuming its resolution is current.

The three modes refuse mixed/noncanonical catalogs, prereleases, ranges,
explicit range strategies and current-version constraints until their
wider semantics are covered. An explicitly aged NuGet default is also
held; any lock-only resolution or graph change requires independent
artifact evidence. Empty catalogs withhold completeness. These modes do
not automatically change the default comparator or grant registry,
artifact or publication authority. The [pinned lookup oracle](../scripts/ecosystem_literal_oracle.py)
exercises 21 exact literal cases, across actual manifest readers and
reference lookup, then compares both the explicit mode and unmodified
read-only default projection for each. The projection chooses these three
modes only when no resolved root or matching package rule already defines
versioning. This is not the full range or NuGet grammar.

### Numeric versioning

The default `versioning` is `semver`. Select the narrower numeric subset of
`loose` explicitly for managers whose extracted pins use one or two decimal
components. For example:

```json
{
  "packageRules": [{
    "matchManagers": ["github-actions", "dockerfile", "nvm"],
    "matchCurrentValue": "/^v?[0-9]+([.][0-9]+)?$/",
    "versioning": "loose"
  }]
}
```

In this mode a pin and its replacement must each have the same number of
components (one, two or three). A leading `v` must be present on both or
neither. For example, `v4` can advance to the recorded tag `v5`. A release
list containing only `v5.0.1` cannot establish that `v5` exists. Registry
snapshots should preserve original tag spelling. Docker `1.10` sorts after
`1.9`. Suffixes, prereleases, leading zeroes, build metadata and numeric
overflow are rejected by the numeric parser. This intentionally covers
only a subset of upstream loose versioning.

For a literal GitLab repository include list with one project, ref and file,
set `versioning: "semver-coerced"` explicitly on the
`gitlabci-include` / `gitlab-tags` pair. This finite subset orders one to three
stable decimal components (optional lowercase v and zero padding) and
publishes only an exact observed label. Plain short numeric YAML refs must
remain quoted. The exact current ref is required in the supplied catalog;
different spellings of the same numeric rank are held. No general coercion
or range support, registry access or GitLab operation is added. Newly
recognized noncanonical refs remain held with an unsupported-current
diagnostic under the previous default SemVer mode; the existing canonical
default selection and standalone edit contract are unchanged.

A direct flat `cpanfile` of ordinary quoted `requires` module declarations
supports an explicit `versioning: "perl"` rule for `cpanfile` / `cpan`.
Stable decimal fractions of one to six digits follow Perl's right-padded
three-digit grouping (e.g. `1.02` orders as 1.20.0 and `1.002003`
as 1.2.3); canonical dotted triples use their numeric coordinates.
Only an exact observed advancing catalog label is edited. Different raw
labels sharing a numeric rank are held. The exact current label must occur
in the supplied catalog. The flat quoted module shape excludes the
separate Perl language directive, requirement operators, phases,
prereleases and arbitrary Perl execution. Newly recognized noncanonical
decimal literals remain held with an unsupported-current warning by the
previous default SemVer selection; established canonical default and
standalone edit behavior remain unchanged.



For comparisons only, missing trailing components are treated as zeroes.
This also applies to `matchCurrentVersion` and `allowedVersions`.
`matchCurrentValue` inspects the original text. The last applicable
`versioning` rule wins over the root option. A rule selecting versioning
cannot depend on `matchCurrentVersion` or `matchUpdateTypes`, since parsing
precedes both decisions. Other rules can still use these filters.

Strict SemVer generally rejects short pins. The default Cargo requirement
parser and GitHub-hosted runner label parser handle their own short forms.
Providers must independently support extraction and editing of each pin.
Selecting numeric mode cannot enable arbitrary expressions, branch names,
digest rewriting or unsupported provider formats.

### Biome schema versions

`customManagers:biomeVersions` selects `biome.json`, `.biome.json`,
`biome.jsonc` and `.biome.jsonc` at the root and in subdirectories.
The projection supplies an npm dependency on `@biomejs/biome` from a
literal top-level `$schema` such as
`https://biomejs.dev/schemas/1.9.4/schema.json`. It edits only the
version component. Comments, line endings and other occurrences of the
same value remain unchanged. No schema is fetched.

The reader accepts comments and trailing commas in this preset. It
does not execute JSONata. It recognizes the pinned expression with
its exact templates. Local schema paths and other origins produce no
dependency. Duplicate object keys, escaped target strings, invalid
versions and documents over 1 MiB are held. This is a narrower input
set than the upstream general split expression and JSON5 fallback.

## Structural JSON projections

Renovo accepts a small, declarative subset of Renovate's `custom.jsonata`
syntax. It navigates JSON objects and arrays without evaluating scripts.
For example, this configuration finds version fields in a tool catalog:

```json
{
  "customManagers": [{
    "customType": "jsonata",
    "fileFormat": "json",
    "managerFilePatterns": ["tools.json"],
    "matchStrings": [
      "tools.packages.{ \"depName\": name, \"currentValue\": pin.version, \"datasource\": \"npm\" }"
    ]
  }],
  "packageRules": [{
    "matchManagers": ["custom.jsonata"],
    "groupName": "tools"
  }]
}
```

For this example, a release of `npm:widget` can change only the nested
`pin.version` string. The unrelated note retains its original bytes.

```json
{"note":"1.0.0","tools":{"packages":[{"name":"widget","pin":{"version":"1.0.0"}}]}}
```

- Start at the root with an object projection, or navigate through dotted
  field names to an object or array of objects. An absent selector yields
  no matches. Paths allow up to 16 ASCII identifiers of at most 128 bytes,
  beginning with a letter or underscore. Backticks quote a literal key
  such as `` `package-name` `` or `` pin.`release.version` ``. Quoted keys
  also accept spaces, dots, hyphens, slashes, `@` and initial digits.
  Each path step visits intermediate
  arrays of objects in document order. When records already use the expected
  fields, a [direct selector](jsonata-records.md) can omit the projection.
- Set exactly one of `depName` and `packageName`, plus `datasource`, through
  field paths or double-quoted JSON literals without commas. Literal
  `depNameTemplate`, `packageNameTemplate` or `datasourceTemplate` values
  can provide omitted metadata. `currentValue` must reference an unescaped
  literal SemVer string. Projection keys require double quotes.
- Inputs are strict JSON up to 1 MiB, or double-quoted JSONC with comments and
  trailing commas in files ending explicitly in `.jsonc`. Comments, whitespace
  and other literal values retain their exact bytes. No broader JSON5 syntax.
  Duplicate keys, ambiguous or overlapping
  matches, missing required row fields and invalid version strings fail.
  Publication replaces only the validated version span, then checks that
  the new dependency is extracted exactly once. Regex and JSON managers
  share the match limits and can be filtered separately by `enabledManagers`.
- A [literal equality filter](jsonata-records.md#filtering-a-mixed-catalog)
  such as `tools.packages[kind="npm"]` can restrict the last selector step
  before reading the projected fields.
- A single terminal array index, such as `$[0]` or `tools.packages[1]`,
  selects one object directly or before an object projection. Indices are
  canonical decimal 0 through 4095. All preceding path steps must be objects,
  not intermediate arrays. Missing paths and out-of-range indices yield no
  dependency; terminal nonarrays and nonobject selected entries fail.
- No functions, other predicates, computed fields, wildcards, other indexes, YAML, TOML,
  digest edits or arbitrary JSONata evaluation are supported.

## Preset coverage and rejection

The resolver accepts individual name-based presets whose criteria can be
evaluated on an offline dependency. These selectors merge by concatenating
`matchPackageNames`, `matchDepNames`, `matchManagers`, `matchDatasources`,
`matchSourceUrls`, `matchCategories` and `matchUpdateTypes` in declaration order. For example,
`group:linters` includes selectors inherited from both ESLint and Stylelint,
alongside names such as Prettier. Later package rules still override the
group for a dependency.

- Additional `packages:` selectors are `jsTest`, `jsUnitTest`, `test`,
  `unitTest`, `phpUnitTest`, `postcss`, `googleapis`, `mapbox`,
  `phpLinters`, `emberTemplateLint`, `tslint` and `linters`.
- Additional `group:` presets include `linters`, `postcss`, `googleapis`,
  `definitelyTyped`, `boto`, `pnpm`, `codemirror`, `fortawesome`,
  `commander`, `rubyOmniauth` and `rubyOnRails`. The four test groups
  `jsTest`, `jsUnitTest`, `test` and `unitTest` also have `NonMajor` variants.
- The [pinned inventory](upstream.md) contains 21 monorepos selected by
  package name. Use `monorepo:oxlint` in a package rule or
  `group:oxlintMonorepo` at the top level. The other supported identifiers
  are `angularmaterial`, `apache-camel`, `apache-poi`, `aws-java-sdk`,
  `aws-java-sdk-v2`, `axis2`, `babel6`, `clarity`, `embroider`, `forge`,
  `fullcalendar`, `oracle-database`, `prometheus-simpleclient`, `russh`,
  `solid`, `spfx`, `spock`, `syncfusion-dotnet`, `testing-library` and
  `wordpress`.

`group:monorepos` requires a [pinned offline catalog](#pinned-monorepo-catalog).
Without it, the individual selectors below remain available. A package
name alone cannot establish repository identity.
`config:recommended`, `config:best-practices`, `config:js-app`,
`config:js-lib` and `group:recommended` are also rejected, including
attempts to supply an empty catalog entry under those names. Their
expansions include unimplemented policy, security, replacement or grouping
rules. An explicit list of supported presets allows staged adoption and
does not provide the full behavior of those bundles.

### Major-update presets

`docker:disableMajor` and `docker:enableMajor` append a rule matching the
Docker datasource and the major update type. This applies across managers.
`helpers:disableTypesNodeMajor` targets major updates of exactly
`@types/node`. It does not select similarly prefixed packages. Ordinary
package rule ordering applies, including a later explicit override.
These presets leave minor and patch updates alone. They do not turn on
digest pinning, authorize a pull request or disable a manager.

## Docker image flavors

The Docker datasource treats the dash suffix as an exact, case-sensitive
compatibility constraint. An image pinned to `1.2.3-slim-bookworm` can
advance to `1.3.0-slim-bookworm`. Versions ending in `-slim`, `-alpine`,
a different distro version, or no suffix are incompatible. The planner
requires the same component count. Default and loose selection also
require the same leading `v` convention. The numeric part controls
release ordering and version constraints. A dash
suffix is retained even when `ignoreUnstable` is enabled.

The default planner accepts three-component Docker tags. Use this rule
to opt into one- and two-component tags such as `20-alpine3.20` and
`3.12-slim` as well:

```json
{"packageRules":[{"matchDatasources":["docker"],"versioning":"docker"}]}
```

The `loose` option for the Docker datasource follows the same precision
and flavor constraints and requires canonical unsigned decimal components.
Explicit `docker` versioning on Docker images additionally supports
[leading zeroes and longer numeric sequences](providers.md#docker-differential-replay).
It accepts optional `v` or `V` on either side and emits the exact observed
tag. After the final component, an attached word of ASCII letters, digits
and underscores marks a prerelease subject to `ignoreUnstable`. Initial
digits belong to the last numeric component. For example, `1.2RC1` and
`1.2preview_2` have markers. `1.2-RC1` has a compatibility suffix. Whole
tags of 7 to 40 lowercase hexadecimal characters with at least one letter
are excluded as possible commits. Use `docker-calendar` for strict
zero-padded year and month tags. An optional dash must be followed by
one or more ASCII letters, digits, periods, underscores or hyphens. The
full tag is bounded to 128 bytes. Digest references, dotted markers and
aliases such as `latest` remain outside this parser.

For explicit Docker versioning, `allowedVersions` and `matchCurrentVersion`
regexes see the entire observed tag including prefix, spelling and suffix.
Numeric range constraints remain unsupported for tags with four or more parts and
prerelease markers containing underscores.

## Source URL selectors

Pass the optional snapshot field `sources` or the sixth argument to
`planner::plan_with_sources` when using `matchSourceUrls` or source-based
presets. The trusted metadata adapter supplies the source for each
`datasource:name` key. When a source URL rule is present, every dependency
remaining after root filters needs an explicit entry. A missing entry
fails planning. JSON `null` records a completed lookup with no source
URL and does not match even a negative-only source selector. Pass metadata
for the same revision and registry snapshot as the release list.

```json
{
  "files": {"package.json": "{\"dependencies\":{\"react\":\"18.0.0\",\"react-dom\":\"18.0.0\"}}"},
  "config": "{extends:['group:reactMonorepo']}",
  "releases": {"npm:react":["18.1.0"],"npm:react-dom":["18.1.0"]},
  "sources": {
    "npm:react": "https://github.com/facebook/react",
    "npm:react-dom": "https://github.com/facebook/react"
  }
}
```

Only canonical HTTPS URLs up to 2,048 bytes without user information,
query parameters or fragments are accepted. These values are matching
data only. The planner never follows them or authorizes network access.
Source identity applies to the entire package lookup. Do not combine
different registries or version-dependent source identities under one key.

Use `group:reactMonorepo` at the top level or `extends: ["monorepo:react"]`
within a package rule. The supported repository IDs are `angular`, `angular-cli`, `angular-eslint`,
`arrow-rs`, `astro`, `aws-cdk`, `aws-sdk-go`, `aws-sdk-go-v2`,
`aws-sdk-js-v3`, `aws-sdk-rust`, `axum`, `babel`, `eslint`, `gatsby`,
`jest`, `nextjs`, `nuxtjs`, `opentelemetry-rust`,
`opentelemetry-rust-contrib`, `playwright`, `prisma`, `react`,
`react-router`, `rust-analyzer`, `rust-futures`, `rust-wasm-bindgen`,
`sentry-rust`, `serde`, `storybook`, `tailwindcss`, `tanstack-form`,
`tanstack-query`, `tanstack-router`, `tanstack-table`, `tanstack-virtual`,
`tokio-prost`, `tokio-tracing`, `turbo`, `typescript-eslint`, `vite-plus`,
`vitest`, `vue`, `vue-cli`, `vue-language-tools` and `vueuse`.
The nine organization presets are `hapijs`,
`lodash`, `ngrx`, `nx`, `octokit`, `php-enqueue`, `semantic-release`,
`swc` and `twig`.

The [monorepo capture](../fixtures/oracle/monorepos.reference.json)
compares 20 explicit presets at 24 repository URLs. The synthetic manifest
includes two packages per URL and one near miss ending in `-extra`. Pinned
Renovate groups the 48 matches into 20 branches and keeps the 24 near misses
in the fallback group. To refresh, run
`python3 -B scripts/groups_oracle.py PREPARED_ROOT --monorepos`. Replay the
retained reference with `scripts/compare.py` or the planner source tests.
This check covers individual presets only.

### Pinned monorepo catalog

Use `{"extends":["group:monorepos"]}` with `plan` or `plan_with_sources`.
Supply the original text of `lib/data/monorepo.json` from the [pinned
revision](upstream.md) as the string value of `presets["group:monorepos"]`.
Do not reserialize the JSON. Renovo checks the exact bytes against SHA-256
`aa7239faca42a3d2a33a9c955f5a71e8f3258d50c7e6501563cac05412a97282`.
The text counts against the preset budget. Renovo never opens a path,
downloads the catalog, or accepts executable configuration under this key.
Missing or altered data fails planning. Standalone `inspect-config` has no
catalog input and reports the preset as unresolved.

The same verified input also enables individual names without expanding
the full rule set. For example, to group Yarn packages and give a custom
title to ZXing.Net packages, supply the catalog as above and use:

```json
{
  "extends": ["group:yarnMonorepo"],
  "packageRules": [
    {"extends":["monorepo:zxing-net"],"groupName":"barcode readers"}
  ]
}
```

The resolver verifies and parses the inventory once for individual names
in a configuration. A generated group consumes two preset expansions,
one for the group and one for its selector. A direct selector consumes one.
The limit remains 128. Embedded selectors continue to work without the
catalog. Individual groups do not activate unrelated catalog entries.

Pass an explicit `sources` entry for every active dependency, including
`null` for a known absence. Entries obey the existing HTTPS restrictions.
Two aliases containing queries cannot be supplied. The pinned data contains
450 repository IDs, nine organization IDs and 21 package-pattern IDs. The
`clarity` package selector replaces its repository selector in place, so
there are 479 distinct rules. They apply to digest, patch, minor and major
updates. Later user rules can override the result. This expansion does not
enable other policies in `config:recommended` or `config:best-practices`.

Run `python3 -B scripts/monorepo_catalog_oracle.py RENOVATE_ROOT --binary target/release/renovo`
to compare synthetic minor-update assignments with the pinned
`resolveConfigPresets` and `applyPackageRules`. It covers 699 permitted
repository URLs, all organizations and package selectors, overlap order,
local overrides, missing metadata and a near miss. It also checks rejection
of a single appended space in the catalog. Separate batches exercise
479 individual groups and 479 individual selectors, each with a negative
control in its batch. This comparison concerns rule
assignment, not PR creation or branch naming.


### Additional ecosystem groups

`group:pulumi` gives five distinct groups the same title. The slugs
`pulumi-node`, `pulumi-python`, `pulumi-go`, `pulumi-java` and
`pulumi-dotnet` distinguish npm, PyPI, Go, Maven and NuGet updates.
For example, `pulumi-aws` matches on PyPI and stays independent on npm.
`group:drupal-core` matches `drupal/core` and `drupal/core-*`.
`group:allDigest` applies to digest refreshes in `review-digest`,
leaving initial `pinDigest` proposals separate. It does not enable pinning.

Run `python3 -B scripts/ecosystem_groups_oracle.py RENOVATE_ROOT --binary target/release/renovo`
to compare 15 minor updates across nine branches and two digest policy
decisions with the pinned `applyPackageRules` and `branchifyUpgrades`.

Use `group:allApollographql`, `group:remark`, `group:vitePlus` or
`group:gatsbyMonorepo` with captured sources. The first checks Apollo's
GitHub organization. Remark also requires the npm datasource. Vite+
matches the Vite+ and Vitest repositories. The selector aliases
`packages:apollographql`, `packages:gatsby` and `packages:vitePlus` are
available inside package rules. `group:polymer`, `group:primer`,
`group:socketio`, `group:glimmer` and `group:fusionjs` use package names.
These groups reproduce planner labels and membership. Upstream branch
slug preferences are outside the scope of the local Git publisher.

### Runtime and server-side grouping

The following preset IDs take the `group:` prefix. They project the
dependency selectors and group labels into the planner. Message topics,
platform slugs and release discovery behavior are outside that projection.

- `nodeJsWithTypes` joins the Node.js runtime and Docker image selectors
  with npm `@types/node`. Calico, kindest and the devcontainer feature are
  excluded. The npm package named `node` is outside the runtime selector.
  The parent `nodeJs` counts toward the expansion limit. It sets only
  a message topic, which this grouping projection omits. The standalone
  `group:nodeJs` preset remains unsupported.
- `dotNetCore`, `java` and `goOpenapi` scope their matches to Docker,
  java-version and Go respectively.
- `flyway`, `micrometer`, `resilience4j`, `hibernateCommons`,
  `hibernateCore`, `hibernateOgm` and `hibernateValidator` use package
  coordinates. `springBoot` also recognizes the bare dependency name
  `org.springframework.boot`. Other Spring presets use `spring` followed
  by one of `Amqp`, `Android`, `Batch`, `Cloud`, `Core`, `Data`, `Hateoas`,
  `Integration`, `Kafka`, `Ldap`, `Mobile`, `Osgi`, `RestDocs`, `Roo`,
  `Scala`, `Security`, `Session`, `Shell`, `Social`, `Statemachine`,
  `Webflow` or `Ws`.
- `apiPlatform`, `jwtFramework`, `phpstan` and `symfony` target Packagist.
  The exclusions for API Platform packs, Symfony contracts, polyfills and
  other independent releases remain in effect. `illuminate` checks the name.
- `jekyllEcosystem` and `jestPlusTSJest` require captured source URLs.
  The latter adds ts-jest major upgrades to the Jest monorepo group.

The planner test uses 37 synthetic minor candidates checked against
`resolveConfigPresets` and `applyPackageRules` at the pinned revision.
It checks labels and exclusions, including absent source metadata. This
comparison does not establish full branch behavior, Maven range support,
or the presence of a registry adapter for every datasource.

### Short Cargo requirements

The default Cargo manager and crate datasource treat unprefixed, canonical
one- and two-component requirements as caret ranges. Only full stable
SemVer releases are candidates. A compatible release leaves the manifest
unchanged. A release outside the range preserves the number of components.
When crossing into a new nonzero major, a two-component requirement starts
at that major's `.0` line. Versions prefixed with an operator, wildcards and
compound short constraints are outside this subset.

| Requirement | Synthetic release | New manifest value |
| --- | --- | --- |
| `0.4` | `0.4.8` | unchanged |
| `0.4` | `0.5.4` | `0.5` |
| `0.4` | `1.3.7` | `1.0` |
| `1` | `1.1.4` | unchanged |
| `1` | `2.3.7` | `2` |
| `1.2` | `2.3.7` | `2.0` |

These cases use the pinned Renovate Cargo extractor, manager
`getRangeStrategy` with `auto`, and versioning `matches` and `getNewValue`
with synthetic releases. The project and fuzz manifests supplied the
sample requirements. The path-only dependency in the fuzz target is
excluded. The comparison covers requirement text only. A compatible
release may still need lockfile maintenance, and no such update is
inferred from this manifest-only plan. Full three-component requirements
retain the existing planner behavior.

## Explicit manifest range strategies

For npm manifests, `rangeStrategy: "auto"` preserves a compatible caret
or tilde floor. For example, `^1.2.3` stays unchanged when the only available
release is 1.4.2. A new major 2.3.7 produces `^2.0.0`. Use stable three-part
requirements with an optional `^` or `~` prefix. Explicit auto requires the
original unambiguous npm manifest. For stable three-part peers the
pinned default chooses widening, with these manifest results.

| Existing peer | New release | Proposed declaration |
| --- | --- | --- |
| `1.2.3` | 1.3.3 | `1.3.3` |
| `^1.2.3` | 2.5.6 | `^1.2.3 \|\| ^2.0.0` |
| `~1.2.3` | 1.2.9 | Unchanged |
| `~1.2.3` | 2.5.6 | `~1.2.3 \|\| ~2.5.0` |

Tildes append a new minor line. Carets append a major line, or the
compatible minor or patch floor for version zero. Subsequent runs recognize
up to 32 increasing, nonoverlapping compatibility lines ending with a
caret or tilde arm. Earlier arms may mix exact, caret and tilde requirements.
The final operator determines how the next arm is formed. For example,
`1.2.3 || ^2.0.0` appends `^3.0.0` for 3.4.5, while
`^1.2.3 || ~2.4.5` appends `~3.4.0` for that release. Existing
arms can start above the line floor. For example, `^1.2.3 || ^2.4.5`
widens to `^1.2.3 || ^2.4.5 || ^3.0.0` for release 3.4.5. Only the new
arm must start at the floor. The editor rejects removal, reordering,
changes to the final operator and multiple new arms in one edit.
Local round-trip tests cover direct and aliased peer declarations.

Use `{"extends":[":widenPeerDependencies"]}` to apply widening to peers
while retaining the configured strategy for other sections. In projects
with several managers, scope the equivalent package rule to npm.

```json
{
  "packageRules": [{
    "matchManagers": ["npm"],
    "matchDepTypes": ["peerDependencies"],
    "rangeStrategy": "widen"
  }]
}
```

Renovo accepts `widen` only on a direct package rule whose resolved
`matchDepTypes` contains exactly `peerDependencies`. The original manifest
must identify an unambiguous npm or Bun peer declaration. A global or
manager-level `widen`, a wildcard section or a second section is rejected.
The preset itself has no manager filter. A matching dependency without
section metadata stops planning. Later package rules can override the
strategy. Exact peers still receive exact versions. The
[pinned comparison](../scripts/peer_oracle.py) checks the preset and rule
against the npm default and automatic strategies before comparing Renovo's
manifest edits.

The comparison also replays the two peer histories that have simultaneous
major and non-major proposals. The pinned lookup runs on both sibling
edits and on the combined result, always with the original release list.
Taking the non-major change first leaves a major proposal. Taking the
major change first does not backfill a lower line. Renovo then applies
these targets to a two-member npm workspace with one aliased peer. Across
four policy forms the check covers 24 plans and 16 exact manifest patches,
including a threshold of three and a catalog with only one eligible major.
Each sibling must independently meet the group minimum and name the exact
member files. This checks preview edits only. It does not authorize shared
lock generation or publication.

Overlap checks compare each existing arm’s actual lower bound to the
previous arm’s inclusive end. This preserves gaps in `1.2.3 || ^1.4.5` and
`1.2.3 || ~1.2.5` while rejecting overlaps such as `^1.2.3 || ~1.4.5`.
Unions ending in an exact pin also remain unsupported. For example, the
pinned resolver appends `1.4` to `1.2.3 || 1.4.5` for 1.4.6, which admits
other patches on that minor line.
This comparison covers manifest edits only. It does not certify consumer
compatibility, peer installation or lockfile generation.

The pinned Renovate npm manager chooses `update-lockfile` for these ordinary
requirements when the strategy is omitted or set to `auto`. Renovo's explicit
auto covers the manifest change only. It does not produce separate lockfile-only
proposals or infer the locked version. Omitting the option retains Renovo's
previous behavior, which can raise compatible range floors.

To opt in for the npm manager alone, use this configuration.

```json
{"npm":{"rangeStrategy":"auto"}}
```

The npm block accepts `rangeStrategy` with `auto`, `replace` or `bump`,
as well as [`ignoreDeps`, `includePaths` and `ignorePaths`](#manager-option-inventory).
An empty npm block inherits an earlier setting. The
manager strategy takes precedence over the root strategy even if a later
configuration layer changes the root. Matching package rules apply last.
The npm block leaves Bun catalogs on their own strategy, even when the
datasource is npm. These precedence checks use the pinned Renovate
`getManagerConfig`, `applyPackageRules` and `resolveRangeStrategy` behavior.

Use `rangeStrategy` in the root config or in an ordered package rule. The
`:preserveSemverRanges` preset adds a wildcard rule with `replace`. Scope
rules by manager in mixed repositories. An active unsupported manager,
non-SemVer mode or incompatible requirement fails planning. Combining
`matchUpdateTypes` and `rangeStrategy` in one rule is invalid because
the strategy precedes update classification.

`:doNotPinPackage(@org/kit)` adds a `replace` rule for that package.
Renovo accepts a single literal, lowercase npm-style name, including a
scoped name. Wildcards, template arguments and extra parameters fail
resolution. With an npm `bump` policy and a declared `^1.0.0`, the exception
keeps an in-range floor while still allowing `^2.0.0`. A later matching
rule may override it. Development pin previews accept a
[restricted policy mode](public-replay.md#checking-the-development-pin-policy).
A per-package exclusion blocks that mode, which requires all development
ranges to use pinning.

The [locked catalog comparison](../scripts/npm_bump_oracle.py) uses
synthetic npm releases. Four additional cases compare scoped and unscoped
package exceptions and their nonmatching siblings against the pinned
preset resolver, package rules and npm lookup.

| Current requirement | Release | `replace` | `bump` |
| --- | --- | --- | --- |
| npm `1.2.3` | 2.3.7 | 2.3.7 | 2.3.7 |
| npm `^1.2.3` | 1.3.5 | No change | ^1.3.5 |
| npm `~1.2.3` | 1.3.5 | ~1.3.0 | ~1.3.5 |
| Cargo `1.2.3` | 2.3.7 | 2.0.0 | 2.3.7 |
| Cargo `0.4.1` | 0.5.5 | 0.5.0 | 0.5.5 |
| Cargo `=1.2.3` | 2.3.7 | =2.3.7 | =2.3.7 |

The table and editor round trips in the planner tests use values obtained from
the pinned Renovate npm and Cargo versioning modules' `getNewValue` calls.
These are scoped manifest checks. Renovo suppresses compatible range rewrites,
including any lowering of a tilde minimum. It does not schedule a lock-only
update. Bun dependencies using npm follow the npm rules. Both modes support
stable numeric three-part requirements with an optional `^`, `~` or `=`.
Bare one- and two-part Cargo requirements also support `replace`. A short
Cargo `bump` would require the editor to expand precision and is rejected.
Only canonical, stable release labels participate. Age and version filters
use the selected release, even when the written lower bound differs.

The [npm range capture](../fixtures/npm-ranges/selection.reference.json)
uses the pinned npm extractor, range resolver, current-version resolver,
release filters, buckets and update generator. It records four modes for
13 synthetic inputs. Run `python3 -B scripts/npm_ranges_oracle.py --binary target/release/renovo`
to compare 13 manifest decisions each for explicit auto, replace and
migration to npm auto. Two upstream auto decisions affect only the lock.
Run the same command with `--mode bump` to check 13 explicit bump decisions.
Three locked declarations share a synthetic npm v3 graph checked by
`verify-npm-graph` before planning. Its root declarations, resolved nodes
and locked versions match the test inputs. Registry locations and integrity
metadata are synthetic and provide no artifact authorization. The ten
unlocked declarations use a separate manifest without a sibling lock.
This distinction matters when the catalog contains only 1.4.2 for
`^1.2.3`. With a sibling lock, the lowest published compatible release is
already 1.4.2. A preselected target without a lock would raise the floor.

The separate `--mode default` diagnostic still finds 11 manifest differences
in the 13 cases and exits nonzero. The omitted strategy retains Renovo's
existing selection semantics. No upstream capture changed.

The separate `inspect-npm-lock` command reads a JSON envelope from stdin
with `schema: 1`, `manifest` and `lock` as original JSON strings, `package`
as one root npm dependency name, and `releases` as a strictly increasing
array of 1–16,384 stable versions inside its existing range. Include the
currently locked release. Only full `^x.y.z` and `~x.y.z` requirements in
`dependencies` or `devDependencies` on an audited npm v3 graph qualify.
Cross-range catalogs, ambiguous declarations, missing baselines and
unsupported graphs fail. The command returns the locked version, the
highest newer compatible candidate or null, and a `lock_only` flag.

This is a catalog observation before repository policy, scheduling,
release age, or checking whether a new dependency graph would resolve.
It neither authenticates registry metadata nor authorizes artifact changes.
It produces no manifest edits, jobs or branch inputs. The separate
`locked_only` approval mode raises manifest floors and keeps resolved
versions unchanged. Run
`python3 -B scripts/npm_lock_oracle.py RENOVATE_ROOT --binary target/release/renovo`
to compare three synthetic locked declarations against pinned Renovate,
including both lock-only outcomes and one already-current lock.

Run `python3 -B scripts/peer_oracle.py RENOVATE_ROOT --binary target/release/renovo`
with the prepared pinned checkout for 24 caret, nine tilde, three
exact and eleven mixed peer cases plus 30 repeat plans. The check compares
all 34 proposed edits under root auto, the npm-specific setting produced
by `migrate --npm-auto`, `:widenPeerDependencies` and its explicit rule. For
`^0.4.1` with releases 0.4.1, 0.5.5 and 1.2.3, it expects separate proposals
appending `^0.5.0` and `^1.0.0`. Each case includes a release satisfying the
last arm. Sparse catalogs can differ. Given `^1.2.3 || ^3.0.0` and only
1.2.3 and 2.7.7, pinned Renovate appends `^2.0.0`. Renovo skips that
proposal to preserve increasing order.

A local cross-check used 126 single-release plans against the pinned
`getNewValue` API. Each supported requirement was tested with a patch, minor
and major candidate and each applicable strategy. Of these, 124 produced
identical manifest requirements. In two npm tilde cases the raw upstream
formatter would lower the existing minimum (`~1.2.3` to `~1.2.0` for a
1.2.4 release, and `~0.0.1` to `~0.0.0` for 0.0.2). Both plans deliberately
retained the original requirement. This probes the formatter in isolation,
so it does not imply that upstream would open such a pull request.

### Frozen Cargo policy comparison

Using the 14 registry dependencies and synthetic release lists in
`fixtures/cargo-ranges/self.snapshot.json`, the pinned Renovate preset
resolver, Cargo extractor, package rule evaluator, release bucketing,
update generator and branch planner produced these results. The probe
supplied no source URLs and compared manifest edits only.

| Renovate profile | Branches | Manifest edits |
| --- | ---: | ---: |
| Defaults | 6 | 6 |
| `config:recommended` | 6 | 6 |
| Three ordered rules | 5 | 6 |
| `config:recommended` followed by the rules | 5 | 6 |

The first rule groups Cargo crate requirements as Rust with `replace`.
A later path rule moves `fuzz/Cargo.toml` to Fuzz. A final name rule
combines the major upgrades of regex and serde in Runtime. The test
`frozen_cargo_defaults_and_ordered_package_rules` checks Renovo's default
and explicit rule plans against those partitions and exact requirements.
Renovo labels are local group identifiers. Upstream branch names and
single-dependency titles are outside this comparison.

The pinned `config:recommended` expanded to 778 package rules plus dashboard,
path exclusions, NuGet settings and custom managers. The matching Cargo
partitions on these two files do not establish bundle compatibility.
Planning with the full preset still fails explicitly.

### Recommended path exclusions

Use `{"extends":[":ignoreModulesAndTests"]}` to apply only the path
exclusions from the recommended bundle. This preset filters paths before
the planner checks release records. It does not prevent initial file
discovery or extraction. No exclusions are enabled by default.

The excluded directories are `node_modules`, `bower_components`, `vendor`,
`examples`, `__fixtures__`, `.mise/locks` and `.config/mise/locks` at any
depth. The preset also excludes `__tests__`, `test` and `tests` except for
the NuGet manager. Paket and other managers using the NuGet datasource
still follow the global rule. The preset matches case-sensitive path
components, so `TESTS` and `testing` remain eligible.

Later `ignorePaths` replaces the global list. The separate
`nuget.ignorePaths` override takes precedence for that manager, even
when set to an empty list. These cases were checked against the pinned
preset resolver, manager configuration merge and file filter. NuGet
also accepts `includePaths` and `ignoreDeps`.

### Cross-manager group templates

The pinned `branchifyUpgrades` check used an npm manifest, a custom regex
pin from the npm datasource and a Docker update with the same name and
version. Without a grouping rule, upstream placed all three on
`renovate/widget-1.x`. Renovo keeps `npm:widget` and `docker:widget` separate
by default. Set `groupName: "{{depName}}"` to combine them explicitly.
This only changes the plan partition. Manager and datasource identities
remain attached to each update.

The same probe confirmed that `matchManagers` uses `custom.regex` and
`{{manager}}` renders `regex` in a group name or slug. The structured JSON
manager follows the corresponding `custom.jsonata` and `jsonata` convention.
For a group per registry and package, use `{{datasource}} {{packageName}}`.

### Opt-in recommended grouping

`{"extends":["renovo:recommendedGroups"]}` enables the **55 explicit group
rules** from the pinned Renovate `group:recommended` expansion in their
original order. The local preset is opt-in and requires the `sources`
snapshot described above. Supply an entry for every lookup, including
`null` for a known absence. Local package rules can override the groups.
For example, a later rule for `symfony/console` with a new `groupName`
also clears the inherited `symfony` slug.

The pinned upstream expansion has 56 constituent presets and 57 rules.
Two rules set commit message topics only (Node.js and Gradle). Renovo
omits those and retains the other 54 presets, including both Spring Boot
rules. The bundle preserves the five explicit slugs for API Platform,
Glimmer, go-openapi, Illuminate and Symfony. Individual presets retain short labels when
unambiguous. Their slugs participate in group identity before rendering.
For example, a package rule setting `groupSlug: "all-minor-patch"` joins
the matching `group:allNonMajor` group for minor and patch updates.
Major updates keep their individual groups when they have no group name.
The SemVer planner ignores the slug on an unnamed update type only when
the same setting resolves with a group name for another update type of
the same dependency. A slug with no such group still fails validation.
The group name must render to a nonempty label. Repeating the preset
title alone resets the slug and splits the group. The plan displays the
slug when explicitly requested or needed to distinguish the two labels.

The regression test compares the digest of the 55 resolved rule objects
against the pinned `resolveConfigPresets` result. To reproduce the reference,
select entries containing `groupName`, remove `description`, preserve array
order and encode as compact UTF-8 JSON with sorted object keys. A second
test checks nine cases observed with `applyPackageRules`, including a
major-only selector, source URLs and an excluded Symfony package.

This local projection does not supply monorepo discovery, commit message
topics, dashboard behavior or other policies from `config:recommended`.
The full upstream preset names remain rejected.

Run `python3 -B scripts/presets_oracle.py --binary target/debug/renovo`
for an offline check against the recorded nine-dependency snapshot. To
regenerate the reference, supply `--capture` with the prepared, pinned
Renovate source tree. The probe provides fixed release candidates as
inputs to `applyPackageRules` and `branchifyUpgrades`. It compares the
actual eight branch partitions, nine updates and selector values. The
release lookup and upstream extraction stages are outside this probe.

### Scoped dependency exclusions

Use `ignoreDeps` in a package rule to exclude exact dependency names for
selected managers, datasources or captured source URLs. For example:

```json
{"packageRules":[{"matchManagers":["npm"],"matchDatasources":["npm"],"ignoreDeps":["widget"]}]}
```

This leaves a Bun reference to the same npm package eligible. The name
comparison is case-sensitive and literal. Lists append across matching
rules, so neither an empty list nor a later `enabled: true` restores an
ignored name. The planner skips ignored dependencies before checking
release records. A missing release record for one of these dependencies
cannot block an otherwise complete group. Source matching still requires
the trusted metadata snapshot. Combining `ignoreDeps` with
`matchUpdateTypes` in one rule is rejected.

The manager options `npm.ignoreDeps` and `bun.ignoreDeps` each append
their own exact names to the root list. A child layer inherits both lists.
For example, `{"npm":{"ignoreDeps":["local"]}}` leaves Bun declarations
eligible even when both managers use the same npm registry package.

For aliases in npm, Bun and Cargo manifests, root, manager and rule exclusions
compare the local declaration name. If `local` depends on the registry
package `library`, use `ignoreDeps: ["local"]` to exclude that declaration.
To disable every alias for a registry package, use a rule with
`matchPackageNames: ["library"]` and `enabled: false`. Release and trusted
source records always use `library`. Library calls without original files
retain the supplied dependency name. The Cargo type oracle also exercises
12 alias cases against the pinned `fetchUpdates` path with dependency
lookups disabled.

Ten matching cases were checked with the pinned Renovate pre-lookup
`applyPackageRules` and the exact-name membership check in `fetch.lookup`.
They cover custom and built-in managers, source exclusions, null sources,
case sensitivity and literal wildcard characters.

### Read-only Renovate default projection

Use `renovo plan-renovate-defaults` with the ordinary snapshot JSON to
compare two independently reviewed upstream defaults **without editing or
migrating the original configuration**: omitted npm range strategy adopts
`auto` for the supported SemVer grammar, and an omitted release-age
buffer adopts 30 minutes. Explicit root, manager, update-kind and ordered
rule overrides retain precedence, including an explicit null age buffer.
It reports the ordinary plan evidence with
`scope: "npm_auto_and_release_age_buffer"`. The additional supported
canonical ecosystem default names (`helm`, `hashicorp`, `nuget`) are
reported separately; the projection uses them only for matching
manager/datasource pairs without an explicit root or scoped comparator.

This is a bounded comparison entry point. The existing `plan`, `patch`,
branch and publisher semantics do not change. It still rejects unsupported
configuration bundles, does not imply authorization, and does not produce
lock-only operations, digest approvals or independently checked artifacts.
Do not pass its projected groups as publication approval. The distinct
`inspect-npm-lock` and verified graph routes remain necessary for a
lock-only observation. It is an incremental path to the eventual default
compatibility, not a claim to support the full preset or lock lifecycle.

The fixed npm oracle now compares this projected entry point using the
original omitted configuration across all 13 synthetic manifest decisions
separately from the ordinary legacy default, explicit npm mode, explicit
strategies and migration. It still reports both upstream lock-only cases.
The fixed age oracle compares the original, unmigrated profiles at each
ordinary npm release boundary. The ordinary omitted strategy remains a
separate known-difference diagnostic until its behavior is migrated safely.

### Read-only migration validation

`renovo migrate` converts supported legacy keys on standard input and emits
the resulting configuration. It preserves unrelated settings, so successful
conversion alone does not establish that the planner supports a preset.
Treat its output as configuration data and keep it out of logs.

`renovo migrate-check PATH BASE_SHA` checks the committed file against the
planner without writing a branch. It rejects an unsupported bundle even
when an individual supported preset is also present. The CLI regression
covers both commands, verifies that Git objects, refs, the index and files
remain unchanged, and plans the converted configuration at the second
before and the exact release-age cutoff.

### Explicit group overrides

An omitted `groupName` or `groupSlug` inherits the current setting. An
explicit `null` clears it in a package rule or update-type block. Replacing
the title also removes its prior slug unless the same rule supplies a new
one. A rule matching `ts-jest` with `groupName: null`, for example, moves
that package out of the recommended Jest group while leaving `@types/jest`
in place.

### Recommended group override identity

Only the opt-in `renovo:recommendedGroups` projection applies two extra
branch identity rules. The public planner result still uses one label per
proposal. The ordinary planner retains separate identities and renders
templates before determining group membership.

- An explicit slug also claims the matching inferred title in the same
  update variant. For example, `Clipped [jest-monorepo] (major)` includes
  both an explicitly grouped update and an update named `jest monorepo`.
  A missing lookup holds the combined proposal. Minimum group size is
  evaluated after combining members. Conflicting explicit titles for one
  slug and multiple targets for one declaration remain errors.
- When replacing a slugged group with a template and no new slug,
  Renovate can derive a slug from the raw template before expansion.
  For example, `{{manager}} {{updateType}}` becomes `manager-updatetype`
  for those previously slugged members. Other members still render
  independently. The shared proposal keeps npm and Composer jobs separate.

Simple inferred slugs use ASCII letters, digits, spaces and hyphens after
removing template braces. The projection also recognizes a single literal
`replace` expression with an optional simple prefix. For example,
`{{replace '/' '-' depName}}` yields the internal group identity
`replace-''-'-'-depname`. It keeps the quote style, removes slashes,
lowercases ASCII and folds spaces to hyphens. The brace-free input is
limited to 128 bytes. Arguments may contain `@`, `_` and replacement
periods, but colons and resulting `--` or `..` sequences disable inference.
Other names keep the original local grouping policy. Explicit `groupSlug`
still requires the canonical grammar. No rendered label is used as a Git
ref or an authorization identifier.

Run `python3 -B scripts/preset_overrides_oracle.py CHECKOUT --binary target/debug/renovo`
against the pinned checkout. All 18 overrides of the nine-dependency
snapshot matched the upstream branch partitions, declarations, target
versions and default display labels, including the two [captured collisions](../tests/fixtures/preset_collisions.json).
Six replacement cases also check the inferred slug, upstream branch name,
and isolation of npm and Composer jobs inside the shared group.

## Read-only GitHub Actions digest policy

`renovo review-digest` evaluates one supervisor-reviewed action reference.
The command reads a strict JSON envelope of at most 16 MiB from standard
input. It performs no lookups and writes no files, grants, patches or
branches. Its output is a policy report. A successful check cannot be
submitted as a publication approval.

The supported action is a block-style `uses:` in a top-level workflow
file. Supply an exact `vMAJOR.MINOR.PATCH` tag. A bare tag represents a
hypothetical `pinDigest`. An existing lowercase 40-character SHA must
have the same tag in an exact [reviewed annotation](providers.md#reviewed-action-commit-substitution)
such as `# vMAJOR.MINOR.PATCH` and represents a `digest` refresh. Changing a version annotation or evaluating an
unversioned ref is outside this command. The complete action path and
occurrence count bind the review. Package rules see the owner and repository
as the dependency name, `github-actions` as manager, `github-tags` as
datasource and `action` as dependency type.

This example runs entirely on synthetic inputs.

```sh
python3 - <<'PY' | renovo review-digest
import hashlib, json
action = "example/widget/install"
tag = "v1.2.3"
source = f"jobs:\n  test:\n    steps:\n      - uses: {action}@{tag}\n"
print(json.dumps({
    "schema": 1, "file": ".github/workflows/test.yml", "workflow": source,
    "source_sha256": hashlib.sha256(source.encode()).hexdigest(),
    "action": action, "current": tag, "next": "b" * 40, "occurrences": 1,
    "tag": tag, "metadata": {"sha": "b" * 40},
    "config": "{minimumReleaseAge:'7 days',packageRules:[{matchUpdateTypes:['digest','pinDigest'],groupName:'actions'}]}",
    "now": 1700000000, "published": 1699395200
}))
PY
```

Use the reviewed workflow's exact UTF-8 bytes and lowercase SHA-256.
The supervisor must independently bind the approved target SHA and the
metadata response to the same repository and tag. Project the response
to its `sha` field only. Supply Unix seconds from a trusted clock and
the publication timestamp of the newest matching release. Commit dates
cannot substitute for this timestamp. For the library API
`planner::digest::review`, index the timestamp by `github-digest:owner/repo`
and target SHA. A missing or null `published` holds an age-gated proposal.

The report includes `update_type`, `group`, `minimum_group_size`,
`minimum_age_seconds` and `status`. The status is one of `disabled`,
`outside_schedule`, `missing_timestamp`, `too_recent` and `checks_passed`.
Consumers must enforce group size separately. Root `digest` and `pinDigest`
settings use the same bounded update-type options as `patch` and inherit
independently. Matching package rules apply last. A slug-only rule can
override the slug for `group:allDigest` refreshes. A first pin stays
ungrouped when the same rule supplies a slug and only the refresh has a
group name. A slug with no named group for either kind fails validation.
Unsupported options, including automatic pinning via `pinDigests: true`,
fail validation.
Neither kind adds automatic SHA updates to the ordinary SemVer plan.

Run `python3 -B scripts/digest_oracle.py RENOVATE_ROOT --binary target/release/renovo`
against the prepared pinned checkout. It supplies an offline GitHub tag
catalog and a fixed clock to Renovate. Upstream extraction, `lookupUpdates`,
and `resolveUpdateTypeConfig` determine the digest kind, age checks and
group. Eight comparisons cover both kinds with missing timestamps,
one second before eligibility, exactly on the boundary and one second
after. Four additional synthetic cases check `:disableDigestUpdates`
on both kinds, with and without an explicit `digest.enabled: true`
override. The preset disables refreshes while leaving initial pin
proposals unchanged. Two cases apply a slug override to a subpath action
under `group:allDigest` and compare the branch selection for a first pin
and a refresh. Eight more reviews isolate annotated upstream
workflow lines and check the tag, current commit, repository identity
and policy result. An added comment forces a hold in each local review
even after refreshing its source hash. Upstream `pinDigests` is enabled only in the
reference process to produce the hypothetical candidate.

### Converting the omitted npm strategy

`renovo migrate --npm-auto` reads JSON5 on stdin and emits a validated
standalone configuration. If neither the root nor npm has an effective
range strategy, it adds `npm.rangeStrategy: "auto"`. Existing package
rules still run after manager defaults. The conversion does not apply
npm behavior to Cargo, Bun or other managers. It does not enable lock-only
jobs or edit Git. It can be combined with `--renovate-age-buffer`.

The npm oracle compares an empty configuration passed through this
conversion with the pinned default on the same 13 range cases. An
unconverted input keeps the original Renovo behavior.

Keep the strategy explicit when importing a supported Renovate configuration.
A sparse release list may describe intended manifest edits. Switching it to
auto can suppress those edits without a warning when the existing ranges
already allow the releases. Compare each group before adopting the migrated
configuration and use the same policy for subsequent approval and execution.
The presence of a lockfile alone does not establish the operator's intent.

Build 77 matched all 13 pinned manifest decisions after migration. The
omitted strategy differed on 11. Migration left the 11 retained plan
baselines byte-identical, but the [public snapshots](public-replay.md)
with synthetic patch releases produced these group counts under a control
policy. Both runs returned zero warnings.

| Project | Omitted strategy | Migrated npm auto |
| --- | ---: | ---: |
| eslint-plugin-with-tsc-error | 14 | 1 |
| mcp-shell-server | 15 | 3 |
| pi-speed-mode | 6 | 3 |
| Six other projects | 45 | 45 |
| Total | 80 | 52 |

Both original public JSON5 policies still fail validation because the
complete `config:best-practices` bundle is unsupported. The table uses
the same replacement policy and synthetic probes as `public_corpus.py`.
A separate replay restricted to already locked versions found three
compatible floor increases in pi-speed-mode under the omitted strategy.
Explicit auto and replace both proposed zero edits across all three npm
projects. The smaller group counts do not establish lockfile freshness.

From the source root, [stage the public inputs](public-replay.md#stage-the-public-inputs)
and use the resulting `SNAPSHOTS` directory. The last diagnostic exits
nonzero when the omitted strategy differs.

```sh
export BINARY=target/release/renovo
python3 -B scripts/npm_ranges_oracle.py --binary "$BINARY" --mode migrated
python3 -B scripts/public_npm_locks.py "$SNAPSHOTS" --binary "$BINARY"
PYTHONPATH=scripts python3 -B - "$BINARY" "$SNAPSHOTS" <<'PYTHON'
import json, subprocess, sys
from pathlib import Path
from check_behavior import cases
from public_corpus import probes, read_files

def run(data, *args):
    return subprocess.run([sys.argv[1], *args], input=data, env={}, check=True,
                          capture_output=True, timeout=30).stdout

def compare(snapshot):
    before = run(json.dumps(snapshot).encode(), "plan")
    config = run(snapshot["config"].encode(), "migrate", "--npm-auto").decode()
    after = run(json.dumps(dict(snapshot, config=config)).encode(), "plan")
    return before, after

plans = [compare(json.loads(p.read_bytes())) for cmd, p in cases() if cmd == "plan"]
print("Unchanged plans", sum(a == b for a, b in plans), "of", len(plans))
inventory = json.loads(Path("fixtures/public-corpus.json").read_bytes())
for name, case in inventory.items():
    files = read_files(Path(sys.argv[2]) / name, case["files"])
    files.pop("renovate.json5", None)
    snapshot = dict(files=files, config="{}", releases={})
    snapshot["releases"] = probes(json.loads(run(json.dumps(snapshot).encode(), "extract")))
    snapshot["config"] = "{packageRules:[{matchManagers:['github-actions'],versioning:'loose'}]}"
    reports = [json.loads(data) for data in compare(snapshot)]
    print(name, [(len(r["groups"]), len(r["warnings"])) for r in reports])
PYTHON
python3 -B scripts/npm_ranges_oracle.py --binary "$BINARY" --mode default
```

### Custom annotation presets

The read-only [annotation matrix](../fixtures/oracle/annotations.json)
covers ten more named presets under `customManagers:`. Append the
following names to that prefix in `extends`.

| Preset name | Recognized declaration |
| --- | --- |
| `githubActionsVersions`, `azurePipelinesVersions`, `gitlabPipelineVersions` | A YAML variable ending in `_VERSION` |
| `makefileVersions` | A literal version assignment, including `:=` and `?=` |
| `dockerfileVersions` | A single-line `ARG` or `ENV` version variable |
| `bitbucketPipelinesVersions` | A single `- export` version assignment |
| `tfvarsVersions` | A double-quoted variable ending in `_version` |
| `helmChartYamlAppVersions` | An image hint and a literal SemVer `appVersion` |
| `valeVersions` | A GitHub release URL with a literal version tag |
| `mavenPropertyVersions` | An annotated property ending in `.version` in `pom.xml` with paired tags and a literal SemVer value. The datasource defaults to Maven. |

The first five rows require an adjacent Renovate annotation with a
datasource and dependency name. The matchers handle literal forms only.
Unknown code, substitutions, alternate line layouts and matching within
free-form scripts may yield no dependency. Matched routing instructions,
version extraction directives and conflicting package names stop the
operation. No network permission is derived from a preset or a URL.
The integration tests verify both the edited bytes and stale-edit denial.
The reference driver resolves each pinned preset before comparing the
extracted values. These tests do not establish full grammar equivalence.

## Recursive custom regex

For `matchStringsStrategy: "recursive"`, supply two through eight patterns.
Each inner search runs on the complete outer match. Named captures from
earlier levels may provide the datasource, package name and template fields.
Only the final pattern can supply `currentValue`. Offsets refer to the original
UTF-8 input, even when the same version text occurs in another section.
Repeated capture names across levels, empty matches, more than 8,192
matches across all levels of a manager, ambiguous edits and unsupported
routing metadata fail closed. A single pattern can use the default strategy.

The pinned extraction comparison covers 21 cases and 28 dependencies at
depths two through eight. Native tests separately exercise precise editing,
stale updates and rejection limits.

### Nested JSON collections

The structural JSON selector maps each path component over a collection
of objects. For example, `tools.packages` visits packages in each tools
row in source order. Missing keys contribute no rows. Non-object path
elements, ambiguous fields and unwritable version spans reject the
extraction. The implementation borrows the original nodes to retain exact
byte ranges. The pinned combined probe matched 34 dependencies in 25
recursive regex and JSON projection cases.

### File filters by manager

The planner applies `includePaths` and `ignorePaths` before looking up
releases. Each of the 117 manager IDs shared by the native fixture suite
and the pinned Renovate inventory can override each list independently.
A missing field inherits the root list. By default, any directory named
`node_modules` or `bower_components` is excluded at every depth, including
under hidden directories. Directory names are case-sensitive. An explicit
root `ignorePaths` replaces both defaults. At either scope an empty array
clears that filter for the scope. A later list replaces the
corresponding earlier list, even when an intervening layer sets the
other field.

```json
{
  "includePaths": ["apps/**"],
  "ignorePaths": ["vendor/"],
  "npm": { "ignorePaths": [] },
  "bun": { "includePaths": ["tools/**"] }
}
```

In this example an npm file under `apps/vendor/` remains eligible.
Bun files must be under `tools/`, where the root exclusion still applies.
Literal exclusions check case-sensitive substrings, so `vendor/` also
excludes `notvendor/`. Use `**/vendor/**` to select directory components.
A positive `*` stays within a segment and can match leading dots.
The selector grammar for package rules is separate. File lists containing
slash-delimited regular expressions or leading negations keep the previous
extended matcher. The built-in directory preset uses the positive path matcher.

The pinned matcher probe checks 30 paths under 19 configurations and
16 preset paths under four configurations for three managers
(1,902 decisions). It merges each configuration with Renovate's
`getConfig()` defaults before calling `getManagerConfig` and
`getFilteredFileList`. The synthetic inputs use
one dependency per file and an empty sibling Bun lock to distinguish Bun
from npm. This is a planning comparison. It does not exercise filesystem
discovery, lock generation or all minimatch features.

### Manager option inventory

Only exact manager names listed in the [shared manager inventory](provider-inventory.md#in-both-inventories)
can introduce root policy objects. Use the same identifiers as the
manifest reader, including the hyphen in `github-actions`. The repository
option reader rejects unsupported names, a serialized `managers` object,
unknown manager fields and manager objects inside package rules.
The read-only inspection report counts unknown names separately.

Manager `ignoreDeps` adds exact names to the root list. Clearing a path
filter does not clear a dependency exclusion. In snapshots with Cargo
or Terraform declaration aliases, the exclusion uses the local name.
The registry package continues to identify version data. The GitHub
digest review applies both the scoped manifest filters and name
exclusions. Manager `rangeStrategy` remains limited to npm and Bun.
This support grants no implicit registry, worker or publication access.

The matcher probe compares the sorted Rust table to the intersection of
the checked-in upstream and native fixture inventories. It rotates all
117 managers through six cases using the real extracted fixture paths
and dependency names. The expected result uses the pinned manager merge
and file filter plus exact membership in the merged exclusion list.
These 702 decisions cover path resets, nonmatching include paths,
direct exclusions and explicit enable or disable flags. They do not test arbitrary manifest grammars or live
datasource behavior.

Each manager block accepts a Boolean `enabled`. A false value excludes
that manager from planning before release lookup. A true value can
replace an earlier manager-level false but cannot override the root
switch or an `enabledManagers` allowlist. Native extraction still lists
recognized declarations. The presets `:npm`, `:gomod`, `:meteor` and
`:enablePreCommit` enable their own manager. `:docker` selects both
`dockerfile` and `docker-compose`. The `docker:disable` preset disables both
and also disables `circleci`. A subsequent `:docker` leaves CircleCI disabled.
Other managers using Docker images retain their own switches.
`:includeNodeModules` resets the
root ignore list to empty, including default exclusions beyond Node.
These presets do not supply registry permissions or install tools.

### Static grouping preset audit

The [catalog comparison](../scripts/group_catalog_oracle.py) checks the
83 static names from the pinned group module separately from generated
monorepo presets. It compares all 80 accepted definitions before expansion,
including ordered lists and parent names, with descriptions removed.
For each accepted name it also compares 27 npm
minor updates with the result of the upstream package rules. It supplies
one explicit null source per package. A missing source is a different
case and can block planning.

The 2,160 decisions include negative matches. A preset for a different
ecosystem should leave these packages separate. This test checks group
labels and membership, exact update identity and checked paths. It
accepts a short label from a standalone preset, but any rendered slug
must agree with the upstream selector. The [reset comparison](../scripts/empty_groups_oracle.py)
also checks eight patch and four major slug overrides against pinned branch
partitions. It does not compare branch names,
message topics or the behavior of an untested package family.

The Gradle and Node.js message-only presets and the full recommended
bundle must continue to report an unsupported configuration until the
planner can execute their complete policies. The separate recommended
group projection remains opt-in.

### ESLint release-age and grouping probe

The probe compares pinned Renovate and an explicit Renovo policy projection
on four declarations in the hash-checked `eslint-plugin-with-tsc-error`
manifest. Renovate resolves the original JSON5 policy against synthetic
patch candidates at three release ages. Renovo plans against the same
manifest and candidates with an explicit three-day age, a 30-minute buffer,
and the ordered non-major and DefinitelyTyped groups. The projection enables
only the four selected packages.

A missing timestamp holds all four updates and produces four warnings.
One second before the cutoff the updates are held without warnings. At
the cutoff the two `@types` packages fall into `definitelyTyped` and the two
runtime packages fall into `all non-major dependencies`. The probe checks
group membership and timing. The original policy still fails normal Renovo
planning. The probe makes no registry requests, checks no lockfile updates,
and runs no Yarn deduplication, artifact jobs, or publication commands.

### Inspecting optional npm release timestamps

`renovo inspect-best-practices-ages --npm-checks` also accepts a root
`minimumReleaseAgeBehaviour: "timestamp-optional"` on the supported inspection
profile. For the fixed npm development dependency, a missing timestamp then
clears the release-age wait. The effective age, internal check filter and
package manager settings retain their existing values. Package rule and
update-type timestamp overrides are unsupported in this profile.

The pinned comparison checks the original public ESLint and Pi policies,
then checks explicitly modified copies that add only the optional root
setting. The separate read-only planner path is limited to the exact npm
declarations described in [release-age migration](#explicit-migration).
The inspection reports policy observations and grants no authority to
change manifests, run package managers, or publish updates.

### Manager release-age policies

A supported manager block can set `minimumReleaseAge` and
`minimumReleaseAgeBuffer`. Each field inherits independently. A manager
value overrides the repository value, a per-kind option overrides the
manager, and matching package rules apply last. An explicit manager
`null` clears the inherited field. A buffer applies only while the
effective age is positive. A positive age requires the trusted clock
and a release timestamp.

The pinned comparison uses four policy layers on the original Pi npm
and Lunox Cargo manifests, with synthetic patch releases and timestamps.
It checks exact group membership at and around age cutoffs and checks
which missing timestamps hold updates. The original public policies
have no manager-local ages. The comparison exercises manifest planning
and does not resolve package locks.

The age-buffer migration accounts for manager values and preserves explicit
manager clears. Fixed best-practices age probes accept npm and GitHub
Actions age and buffer settings before applying the preset and local
rules. They reject other manager age settings outside the probe set.
See the [source attribution example](compatibility.md). Clockless dev-pin policies continue to
reject manager release-age settings.

### Go pseudo-version digest policy

For a Go module requirement, Renovo first selects a release using the
ordinary version rules. Two pseudo-version forms can select digest policy,
`vM.0.0-YYYYMMDDhhmmss-REVISION` and `vM.N.P-0.YYYYMMDDhhmmss-REVISION`.
The current pin and selected release must share the same form and numeric
core and carry different 12-character lowercase hexadecimal revisions.
The selected release then receives the digest group, schedule, and minimum
release age.
The age check uses the trusted publication timestamp for the exact catalog
label. A selected release that fails the digest age check is withheld without
falling back to an older release.

The public inputs include the hash-verified `trending/go.mod` declaration
for `github.com/motemen/go-loghttp` and the two after-release declarations
for `github.com/go-git/gcfg` and `github.com/sergi/go-diff` in `modi/go.mod`.
The latter declarations are indirect and the controls explicitly opt them
into updates. The candidate release labels are synthetic. A separate
native test uses a three-day digest age rule and checks one second before
the cutoff, the exact cutoff, and a missing publication timestamp.

Changes across pseudo-version forms and versions based on prerelease tags
retain ordinary version policy. Catalog input controls release availability,
and existing source and publication checks govern filesystem and Git writes.
