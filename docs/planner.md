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

## Supported configuration

- Built-ins: `group:all`, `group:allNonMajor`, `group:githubArtifactActions`,
  `:disableRenovate`, `:enableRenovate`, `:disableMajorUpdates`,
  `:separateMajorReleases`, `:combinePatchMinorReleases`,
  `:separatePatchReleases`, and `:ignoreUnstable`.
- Filters: `enabledManagers`, `ignoreDeps`, `includePaths`, `ignorePaths`.
- Rule arrays: `matchManagers`, `matchDatasources`, `matchFileNames`,
  `matchPackageNames`, `matchDepNames`, `matchUpdateTypes`.
  A positive match is required if any positives exist. Any matching negative
  rejects the candidate. Glob matching is case-insensitive. Regular expressions
  use Rust regex syntax with `/expression/`, `/expression/i` and optional
  leading `!` for negation. The current data model uses one name for both
  package and dependency name.
- `matchCurrentValue` tests the raw constraint. `matchCurrentVersion` tests
  its parsed version. `allowedVersions` applies to candidate versions.
  Version filters accept Rust semver requirements or regular expressions.
- Root and rule controls include `enabled`, `groupName`, `minimumGroupSize`,
  `separateMajorMinor`, `separateMinorPatch`, `allowedVersions`, and
  `ignoreUnstable`. Root `major`, `minor`, and `patch` accept `enabled`
  and `groupName`. A rule can override defaults for the matching update type.
- Go major updates to v2 or later require an import path migration and are skipped.

## Limits

Resolution caps input at 1 MiB including repeated preset sources, 16 levels,
128 expansions and 4,096 package rules. Full Renovate bundles such as
`config:recommended` require additional presets and policy features. Do not
treat this implementation as equivalent to their expanded configurations.
Grouping uses display names, not a verified upstream branch identity. A plan
with warnings is incomplete and must never authorize stale-branch cleanup.
