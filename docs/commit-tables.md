# Reviewed npm commit table preview

`renovo preview-best-practices-commit-table` reads a bounded private JSON
request. It computes only the `commitBodyTable` suffix, not a subject,
commit, branch, credential use or publication. The normal planner still
rejects unsupported full `config:best-practices` inputs.

The request binds an exact nonzero base SHA to both the repository
profile and the reviewed group observations:

```json
{
  "schema": 1,
  "base": "<base SHA>",
  "profile": {
    "base": "<same SHA>",
    "config": "<raw JSON5>",
    "config_sha256": "<lowercase SHA-256 of exact UTF-8 config>",
    "manifest": "<raw root package.json>",
    "manifest_sha256": "<lowercase SHA-256 of exact UTF-8 manifest>"
  },
  "group": {
    "name": "sample",
    "updates": [{
      "dep": {
        "file": "package.json", "manager": "npm", "datasource": "npm",
        "name": "widget", "current": "^1.0.0"
      },
      "next": "^1.1.0"
    }]
  },
  "observed": {
    "base": "<same SHA>",
    "group": "sample",
    "members": [{
      "update": {
        "dep": {
          "file": "package.json", "manager": "npm", "datasource": "npm",
          "name": "widget", "current": "^1.0.0"
        },
        "next": "^1.1.0"
      },
      "current_version": "1.0.5",
      "new_version": "1.1.0"
    }]
  }
}
```

Every observed member must match a different desired member exactly. The
trusted producer must establish provenance, group membership and actual
installed/resolved versions independently; the supplied digest detects
drift, not authenticity. A range lower bound is never claimed to be the
installed version without an observation. The observed old version must
belong to the exact or caret/tilde declaration, and the stable new version
must match the forward target. Scope, group or version ambiguity fails
closed. No unsupported versioning, manager, nested or workspace manifest,
changed range operator, prerelease, build metadata or free-form table
cell is accepted. Package names are the constrained ASCII npm registry
identifiers, not arbitrary URLs, Markdown or credential-bearing strings.

The pinned root `commitBodyTable` default is false. The ordered native
package-rule projection applies only to the resolved local name, package
name, dependency section and ordinary update type. It renders ASCII table
columns using the upstream left-aligned widths, orders ordinary entries
by local dependency name (regular member before the matching `@types`
pair), and removes repeated registry/version rows without changing their
first position. A disabled table has a null suffix; an enabled table
returns only the Markdown table and one trailing newline. Output is
bounded to one MiB, input to 4,096 group members. The output contract
includes an explicit `full_config_supported: false`.

The fixed public commit-table oracle compares both pinned original JSON5
configurations and five synthetic profiles through Renovate's actual
branch generator. It exercises native raw/canonical policies, reversed
member order, alias selection, per-member opt-out, duplicate registry
rows and an installed version that is not the declaration's lower
bound. The table preview deliberately cannot alter Git's base/tree
candidate identity or existing commit message; applying it in actual
publication remains a separate reviewed integration requirement.

Local verification: Ohm targeted Nextest passed 532 tests (13
environment-dependent skips); target Clippy passed with warnings
denied. The fixed oracle exercised two public and five synthetic
profiles, 14 reviewed members and 28 native table comparisons,
reporting zero unexpected differences. The Python comparison tests
also passed. Commit-message application and publication remain outside
this verified preview scope.
