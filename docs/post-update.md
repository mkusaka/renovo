# Read-only reviewed post-update option projection

`renovo inspect-best-practices-post-update` derives the effective
`postUpdateOptions` for an exact reviewed ordinary root npm group and
reports the pinned upstream first sorted member's option set. It does
not launch a package manager, generate a command line or approve a
worker. The same raw-config/manifest, base, group, aliases and actual
resolved-version binding used by the [commit-table preview](commit-tables.md)
applies, through a common production scope validator.

The request contains that complete commit-table request under
`scope`, plus two independent observations:

```json
{
  "scope": {"schema": 1, "base": "<SHA>", "...": "<full reviewed group request>"},
  "lock": {
    "base": "<same SHA>",
    "path": "yarn.lock",
    "contents": "<exact raw lock bytes as UTF-8>",
    "sha256": "<lowercase SHA-256>"
  },
  "trusted": {
    "base": "<same SHA>",
    "runtime": "yarn_classic",
    "runtime_version": "1.22.22",
    "allowed_options": ["yarnDedupeHighest"]
  }
}
```

The lock observation is bounded to eight MiB and must match its digest,
base and the independently observed runtime family/version. The current
scope accepts only the root Yarn Classic v1 or pnpm v9-format lock
header paired with the corresponding trusted runtime. The pnpm
header may follow one explicit YAML document-start marker (as in the
pinned Pi lock), but arbitrary preceding data is not skipped. An explicit
manifest package-manager version must agree. Header/identity validation
is not full lock graph validation, proof of an installed runtime or
permission to execute it; complete artifact and provenance review remain
external. The dependency scope does not accept arbitrary command names,
URLs, workspace objects or manager overrides.

The pinned option names form a finite typed set. Root and ordered
matching rule arrays are mergeable; duplicate occurrences do not change
the pinned workers' membership tests. Each member's canonical set is
reported in sorted member order, without emitting arbitrary input
strings. The first member's set is reported as a reference observation
only. If members disagree, the entire effect scope is held rather than
unioning another member's options or accepting a first-member grant.

When all members agree, each typed option reports one of
`held_by_trusted_policy`, `not_applicable_to_runtime` or
`worker_unimplemented`. The repository can never add an option to the
trusted allowlist, and the allowlist cannot select the runtime or
establish an actual worker. The current preview intentionally reports
`executable: false` even for a matching trusted option, since no
dedicated worker execution and artifact validation for these projected
effects has been established. No options is distinguished from a
mixed or held option set. This does not claim full repository configuration
or post-update execution support.

The pinned public oracle checks the original ESLint JSON5 (Yarn Classic
lock, `yarnDedupeHighest`) and Pi JSON5 (pnpm lock, no options) plus six
synthetic profiles. It replays the upstream branch generator without
passing lock contents or runtime authorization; only the native
preview receives the reviewed lock binding. It checks rule merges,
duplicate options, first/second member differences, runtime mismatch,
raw/canonical source and trusted allow/deny. The runtime versions in
that replay are fixture observations, not live executable verification.

Verification of the corrected implementation on the combined C6/C7
tree `4b9ed1b32fefdf152728fdfcb1e19991114d6e713990ebdcbec743407390dbc1`:
Ohm targeted Nextest 540 tests passed (13 environment-dependent
skips), target Clippy with warnings denied passed. The actual original
Pi lock bytes, including the YAML document-start marker, and the other
public/synthetic profiles passed all 64 native option comparisons
with zero unexpected differences and zero worker executions. The
initial marker-less diagnostic was not counted as an original-corpus
pass. This commit retains the exact tested C6 code; C7 is independently
recorded.
