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
| Lookup and execution | [149 approved manager and datasource pairs](../tests/lookup_matrix.rs) bind reads to repository, workspace, manager, datasource and package. | Automatic public planning permits only reviewed npm, Cargo and Bundler inputs. The supervisor must control credentials, destinations, pagination, worker isolation and egress. |
| Artifacts | [Lock checks](lockfile.md) validate narrow npm, Cargo and Bundler leaf upgrades. [Job tests](../tests/provider_boundaries.rs) separate Bun and npm changes within one group. | Graph changes need independent verification. Bun catalog edits do not regenerate Bun locks. No general shared-lock resolver. |

## SCM input contracts

The [offline reader](lifecycle.md#joining-an-scm-response-to-publisher-state)
joins a trusted ledger to supplied open requests. Synthetic response tests
cover the following inputs. Each deployment must authenticate its snapshots.

| Platform | Required identity and scope | Remote commands |
| --- | --- | --- |
| `github` | Numeric repository and bot IDs, base branch, PR number, head ref and SHA. [Pinned replay](github-scm.md#offline-replay) adds a verified target observation. | [Read-only list reconciliation](github-scm.md) also requires owner ID and base SHA. [Staging and draft creation](publication.md) use separate approvals. |
| `gitlab` | Numeric target and source project IDs, author ID, project-local IID, target and source branches and SHA. | [Status only](gitlab.md) checks one approved branch pair on GitLab.com. It does not establish author ownership. |
| `bitbucket` | Braced repository and author UUIDs, full source and destination hashes and approved base SHA. | Offline only |
| `bitbucket-server` | Numeric IDs, full branch refs, both commit hashes and approved base SHA. | Offline only |
| `gitea`, `forgejo`, `azure`, `codecommit`, `gerrit`, `scm-manager` | [Vendor-specific identifiers and evidence](lifecycle.md#joining-an-scm-response-to-publisher-state) | Offline only |

`local` uses Git commands and has no PR reader. Missing pages, incomplete
plans and conflicting ownership cannot authorize cleanup or mutation.

## Remaining P10 work

Keep [custom managers and artifact-sensitive inputs](../tests/provider_boundaries.rs)
separate. Custom projections operate on supplied releases. Git submodules,
Hermit, Homebrew, Copier and Batect wrappers need dedicated artifact handling.
Expand real-world grammar and versioning comparisons, validate pagination and
authentication against deployed services, and rehearse recovery before
enabling any unattended publication. See [release gates](progress.md).
