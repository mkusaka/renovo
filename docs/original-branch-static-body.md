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
