# Static PR body templates on the two original trees

This compares **what the pinned template renders from the generated branch**,
not the final text of a live PR. The source is the same seven
[`common_currents` branches](original-branch-presentation.md), in the
same order, with the same 20 members and
[closed-history flags](original-branch-history-source.md).
The catalog is finite and synthetic. Nothing is posted.

## Source boundary

[The source driver](../scripts/original_branch_static_body_oracle.py)
captures the real default `getPrBody` result twice on separate copies of
each generated branch. It keeps the original template and footer, uses
`prepareLabels` and `updatePrDebugData` for a **new** PR, and supplies
only the pinned local or GitHub Markdown formatter and its limiting
functions through an isolated in-memory adapter. The local form is
unmodified Markdown. The GitHub form uses the upstream GitHub formatter,
not a dummy transport or a live platform. The source package version in
the debug trailer refers to the pinned source checkout, not an installed
Renovate release or the Renovo binary.

There is no `initPlatform`, `ensurePr`, remote PR lookup, changelog fetch,
project execution or external package worker. In this catalog every member
has either identical current and new version strings or at least one missing
version. No supplied release notes or changelogs are added. An absent note
in these records **does not establish** that no note or warning could be
added to a real PR. Existing-PR debug data, mutable platform state,
dynamic enrichment and final publication are not covered.

The driver checks every branch against the original source title, base,
automerge and recreation flags, member count, literal update table and
fresh debug trailer. Removing the extra observations must reproduce the
existing presentation and history witnesses as well as all six
repository/scenario records. The optional sections appear in source order:
header, table, warnings, notes, changelogs, configuration, controls, footer.

| Project | Source branch | Members | Local bytes | GitHub bytes |
| --- | --- | ---: | ---: | ---: |
| ESLint | `renovate/pin-dependencies` | 10 | 3074 | 3191 |
| ESLint | `renovate/definitelytyped` | 2 | 1711 | 1756 |
| ESLint | `renovate/lock-file-maintenance` | 1 | 1087 | 1105 |
| Pi | `renovate/github-actions-non-major-updates` | 1 | 930 | 948 |
| Pi | `renovate/pin-dependencies` | 3 | 1835 | 1889 |
| Pi | `renovate/lock-file-maintenance` | 2 | 1025 | 1043 |
| Pi | `renovate/jdx-jactionlint-replacement` | 1 | 1077 | 1104 |

The maximum of these 14 renderings is 3,159 UTF-16 code units, below
half of the pinned 50,000-unit GitHub limit. No long-body truncation
or budget sharing is exercised. On these specific inputs the only GitHub
difference is redirecting 33 Markdown links from github.com to
redirect.github.com. Other Markdown transformations are not implied.

## Reproduction

- Source revision: `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
- Capture driver: `4e8b1c58dffcc2bdfbb75fdca4ce03743f162ed7c0ca60c7095a55e0d7742fc9`, verified Node 24.22.3 Linux x64.
- Pinned [static reference](../fixtures/original-complete-tree-source/branch-static-body.reference.json),
  SHA-256 `34f1c1785eea2783f3c2d8572a6e2e4ab6a7897ca1de89c0faac03f20b0a4253`.
- Source run: 2026-12-31T23:56:56Z to 2026-12-31T23:57:30Z.

Use the [presentation inputs](original-branch-presentation.md) without
changing the trusted source tree, corpus, or earlier response catalog:

```sh
python3 -B scripts/original_branch_static_body_oracle.py \
  --reference-root "$REFERENCE" --public-root "$PUBLIC" \
  --tree-json fixtures/original-complete-tree.reference.json \
  --supplied-source-json "$SUPPLIED" \
  --verify fixtures/original-complete-tree-source/branch-static-body.reference.json
```

## Renovo read-only output

Set `include_static_pr_body: true` on `inspect-original-whole-lifecycle`.
Each existing `source_roster` row gains `static_pr_body` with `local_body`
and `github_body`. This flag is independent of `include_presentation`.
With both off, neither observation appears. With both on, the existing
presentation is unchanged.

[The renderer](../src/planner/operations/composite/original_branch_presentation/static_body.rs)
starts with the internally derived ordered update table. For these exact
profiles only, it adds the applicable pin, maintenance or replacement notes,
the schedule, automerge and rebase text, the close/recreate notice, controls,
footer, and the fresh debug trailer. Identical release-age notes collapse
to one per pin group. The two Monday maintenance groups use the original
schedule; `auto` rebasing is displayed as the template's default wording,
not a claim about a platform's actual decision.

A supported rendering reports `observed_static_template_only`. An unsupported
shape returns `hold_unsupported_static_template` with null bodies. Dynamic
enrichment and existing PR context remain unobserved, and publication is
not authorized. Neither `Enabled.` in a source template nor the presence of
body text on a held row grants an action. The three previously reviewed local
components and four unverified source rows remain unchanged.

## Independent native comparison

- Tested implementation `4c27cde0955d255ef43812a074eb3eee516d2cf6e097e21c8e799c179feb8339`, Rust source tree `cd749d16dae35019c01c9338d5d67f04759103cb4eb1d19f9270c43f0d27f95a`.
- rustc 1.101.0 (4fe83d837 2026-12-22), locked offline debug build, mold, two build jobs, incremental
  compilation and debug info disabled.
- Tested CLI SHA-256: `800de5b90d22bf61f293521d19c35619c5f0dfaa29b95921bf4566f0d1a497b2`.
- [independent-4c27cde0-original-static-body.json](ordinary-reference-evidence/independent-4c27cde0-original-static-body.json),
  SHA-256 `a53608bdf0b8248e295f8c9e452211a004b92efc755439193b8ff65738b53066`. The two disposable original-tree comparisons ran
  from 2027-01-01T00:20:57Z to 2027-01-01T00:22:37Z. Both passed: 3 ESLint branches
  (13 members, 6 bodies) and 4 Pi branches (7 members, 8 bodies). The
  [comparison driver](../scripts/original_whole_lifecycle_oracle.py)
  checks both flags together against the source strings, then verifies
  the entire earlier report and fixture state.
- From 2027-01-01T00:17:04Z to 2027-01-01T00:23:45Z, formatting and strict all-target, all-feature
  workspace Clippy passed. The 15 tests in the `original_complete_tree`
  binary passed with no skips. Nextest marked one passing whole-controller
  case slow (65.862 s). A local log check initially missed the `(1 slow)`
  suffix; all 15 pass lines and the zero-skip summary were checked before
  continuing with the same build. The two whole-controller cases check the
  body-only flag and the presentation-only flag separately, preserving
  the report without those fields. This is not a full-suite result.

Run the same native comparison with the [presentation input variables](original-branch-presentation.md):

```sh
cargo nextest run --locked --offline --all-features --test original_complete_tree \
  --no-fail-fast --test-threads 4
python3 -B scripts/original_whole_lifecycle_oracle.py \
  --reference-root "$REFERENCE" --public-root "$PUBLIC" \
  --tree-json fixtures/original-complete-tree.reference.json \
  --supplied-source-json "$SUPPLIED" \
  --dedupe-reference tests/support/original_yarn_pin_dedupe.reference.json \
  --observation-reference fixtures/original-complete-tree-source/eslint-checkout-v1-observation.reference.json \
  --binary "$BINARY"
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

This evidence covers only the independent build above. It does not establish
live PR, registry, worker, publication, or complete repository compatibility.
