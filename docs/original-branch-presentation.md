# Original branch presentation: common-current source only

The existing [whole-roster controller](original-whole-lifecycle-roster.md)
accepts an optional top-level `include_presentation: true` in its
`inspect-original-whole-lifecycle` JSON request. No new input is required.
When omitted or false, it emits no presentation keys. When true, each
`source_roster` row also carries:

- `presentation.status`: `observed_source_metadata` for the bounded source
  shapes, or `hold_unsupported_source_presentation` with null metadata.
- `presentation.metadata`: the commit message and optional body table,
  PR title, configured columns, rendered update table, assignment arrays and
  ordered per-member display fields. Definitions identify the exact selected
  source template class rather than supplying an arbitrary template engine.
- `presentation.full_pr_body_checked` and `presentation.remote_stage`: false.

The [renderer](../src/planner/operations/composite/original_branch_presentation.rs)
consumes the source members already chosen by the controller, not any
caller-provided rows or presentation text. It matches each dependency back
to its original manager, file, occurrence ordinal, name, declaration type,
current value and datasource. This matters for four package names declared
both as development and peer dependencies. The optional observation does not
alter member selection, any existing hold, local evidence or remote authority.

## Exact scope

Pinned Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114` on the two
original public trees with semantic commits disabled, a fixed source clock
and the same finite `common_currents` catalogs as the original roster:

| Project | Branch under `renovate/` | Source members | Commit table rows | PR update rows |
| --- | --- | ---: | ---: | ---: |
| ESLint | `pin-dependencies` | 10 | 9 | 10 |
| ESLint | `definitelytyped` | 2 | 2 | 2 |
| ESLint | `lock-file-maintenance` | 1 | 0 | 1 |
| Pi | `github-actions-non-major-updates` | 1 | 0 | 1 |
| Pi | `pin-dependencies` | 3 | 0 | 3 |
| Pi | `lock-file-maintenance` | 2 | 0 | 1 |
| Pi | `jdx-jactionlint-replacement` | 1 | 0 | 1 |
| **Total** | **7 branches** | **20** | **11** | **19** |

- The ESLint config enables `commitBodyTable`. Only rows with datasource,
  package name, current version and new version enter the table, preserving
  first occurrence. The Action pin is visible in the PR table but has no
  new version for the commit table. Pi keeps the disabled default.
- All 20 members use the same five PR columns. The Change definition is
  the npm diff link on 14 pins, the lock refresh text on three maintenance
  members, and the default on two digest pins plus the replacement.
  Empty columns disappear. The two Pi maintenance files remain distinct
  source members but produce one identical rendered row.
- All observed commit subjects equal their corresponding PR titles.
  Labels, additional labels, reviewers, additional reviewers and assignees
  are empty on both profiles. That is not a rule for other repositories.
- The Action display digest `4872ff9` is from the synthetic source baseline.
  It is not the distinct local observed checkout receipt. The Docker
  literal and replacement operation remain held regardless of displayed text.

## Evidence and reproduction

The [source oracle](../scripts/original_branch_presentation_oracle.py)
observed `branchifyUpgrades`, ran the actual `getPrBody` metadata pass on a
copy with final template assembly disabled, then called
`getPrUpdatesTable` on those upgrades. It checked all source identities in
order. Removing only the new observation reproduced every previous branch
witness across all six repository/scenario combinations. This did not run
project code, a package worker or a registry lookup against a live service.

The [record](../fixtures/original-complete-tree-source/branch-presentation.reference.json)
is captured solely from that pinned source. SHA-256:
`ad43171a9c377d25d9e88bf414a7aeb8f0755201d6eebb1902c48ad2f30206c6`. The
corresponding [original roster](../fixtures/original-complete-tree-source/branch-witness.reference.json.gz)
has uncompressed SHA-256
`271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859`.
Source capture: 2026-12-31 23:20:10–23:21:04 UTC, Node 24.22.3, binary
checked against its fixed Linux x64 archive.

With the same prepared `REFERENCE` source and `PUBLIC` corpus as the public
reference suite, set `SUPPLIED` to the original supplied source capture
(`json.dumps(shared).encode()` in
[the joint driver](../scripts/original_joint_npm_native_oracle.py), SHA-256
`3e3533e1b1914a6da70b269bd16c41a05f0607f1b8c338d38f16b9ddcfe869da`).
Use a native `BINARY` built from the candidate. These commands verify the
existing source record, then compare both native rosters against it:

```sh
python3 -B scripts/original_branch_presentation_oracle.py \
  --reference-root "$REFERENCE" --public-root "$PUBLIC" \
  --tree-json fixtures/original-complete-tree.reference.json \
  --supplied-source-json "$SUPPLIED" \
  --verify fixtures/original-complete-tree-source/branch-presentation.reference.json
python3 -B scripts/original_whole_lifecycle_oracle.py \
  --reference-root "$REFERENCE" --public-root "$PUBLIC" \
  --tree-json fixtures/original-complete-tree.reference.json \
  --supplied-source-json "$SUPPLIED" \
  --dedupe-reference tests/support/original_yarn_pin_dedupe.reference.json \
  --observation-reference fixtures/original-complete-tree-source/eslint-checkout-v1-observation.reference.json \
  --binary "$BINARY"
```

The [offline Rust cases](../tests/original_complete_tree.rs) independently
exercise each original controller with and without the opt-in. They check
the pinned source message and table strings byte-for-byte, including spaces
and newlines, and require the rest of the report to match. Those two cases
do not depend on a source checkout or a Node installation.

```sh
cargo nextest run --locked --offline --all-features --test original_complete_tree \
  -E 'test(/whole_lifecycle_controller$/)'
```

## Native verification

Tested local source `5b537c65dc198ba8b05588829080065b4f27baf59d1b0147bbd346895e7a7e63`, source tree
`d61b958301f069fde7f16007b9ca3c389f0a78945e381a43d3ae68984fd35a74`, official rustc 1.101.0 (4fe83d837 2026-12-22),
locked offline debug build with two build jobs, incremental disabled and
mold. The same CLI (SHA-256
`169cb282dc32935a17bdf9c7116a7ef2a5a1bce612d2f0f095908fb196d4925b`) passed both independent
[whole-roster comparisons](ordinary-reference-evidence/independent-5b537c65-original-presentation.json). Raw result
SHA-256: `d82cc734882bd94c3e4fa4a01fb83d7bdcc0587e2dcd34a46868f9e196462ab9`. The tests used disposable Git fixtures;
presentation added no writes. The previously checked three local components
and four other held branches remain distinct from all seven displayed rows.

From 2026-12-31T23:41:03Z to 2026-12-31T23:47:09Z, formatting and strict all-target,
all-feature workspace Clippy passed. Selected nextest: 12/12 passed (all nine
original complete-tree cases, including both whole controllers, and three
ordinary table regression cases; one unrelated case filtered out). Not a
full-suite result. The separate Python comparison ran from
2026-12-31T23:44:36Z to 2026-12-31T23:45:54Z and verified both projects.
This evidence belongs to the exact build above, not later integrated trees.

**Limits.** This verifies source presentation for one fixed scenario, not
live target selection or final PR text after template assembly, release
notes, platform formatting and size limits. No branch action or PR write
is requested by the presentation field. AC-05 and AC-11 still require their
separate artifact, lifecycle and publication evidence.

For the separate opt-in fixed-template comparison, see
[static local and GitHub PR bodies](original-branch-static-body.md).
That comparison does not include dynamic enrichment or publication.
