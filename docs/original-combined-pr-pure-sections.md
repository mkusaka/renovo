# Original combined ordinary pure PR sections

This is a separate ordinary display observation, not the full static PR
body or a posted PR. The prior proposed full static-body extension remains
held: the pinned source attaches `packageFiles` to generated branch config,
so the separate stricter no-warning/full-body guard did not pass the previous
common-body equality gate. That guard and all existing common7 body behavior
remain unchanged. No full-body reproduction is claimed here.

The new opt-in source-only comparator calls only the pinned pure section
helpers `getPrConfigDescription`, `getPrNotes`, `getPrExtraNotes`,
`getControls`, and `getPrFooter`. It does not call `getPrBody`, full body
assembly, warning processing, changelog/enrichment, actual registry/badge,
platform, PR/issue/workflow or lock/artifact worker. The pure note text
reflects fixed, observed policy settings, not actual release-age checks or
worker behavior. No source metadata is operation authority.

## Actual fixed independent source observation

Recovered Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, fixed original
capture SHA `3e3533e1b1914a6da70b269bd16c41a05f0607f1b8c338d38f16b9ddcfe869da`,
old presentation SHA `d307de8efe642070c21327208f8e4c3f58de12c013a5dec00e23ed70a704302b`.
Source-only comparator exit 0 (24.7s), complete prior source witness exact,
all 79 branch identities / 168 retained source members, all 69 accepted
ordinary branches / 155 retained members observed as five separate pure
sections; 0 unsupported pure section cases within those 69. The remaining
10 non-ordinary branches / 13 occurrences stay held and are not admitted.
The source presentation and previous branch-history member order, title,
base and recreation flags are cross-checked; common7 old static settings
remain exactly the prior observation. No old full body threshold or output
was changed.

`fixtures/original-complete-tree-source/combined-pr-pure-sections.reference.json.gz`:

- deterministic gzip SHA-256 `3a58c72963907d8eff27e475bc99e056dcd088e000f12b1801651811cc48c3b3`;
- decompressed exact JSON SHA-256 `c9cae58b255cb57350e839221098f3e911cba1604f41cb881f09dfa25f9b042e`.
- 69 ordinary settings: timezone not set; branch/automerge schedule each
  `at any time`; all `stopUpdating`, `automergedPreviously`, `hasGitRef`
  false. Nine pin branches report the behind-base rebase configuration;
  the other sixty report source `auto` and its static conflicted phrasing.
  Sixteen recreateClosed=true (nine pins + seven distinct-target groups).
  Repeat identical Action occurrences do not independently imply recreation.
- Eight configuration description variants (including singular/plural
  ignored-update wording). Nine source pin note branches / 42 npm pin
  members, two bump-note branches / five `source_is_bump` members;
  fifty-eight empty note sections. Nine extra pin range notes. Uniform
  controls and footer fragments. These are inert Markdown text, not
  actual permission/rebase/approval/publish actions.

The independently implemented native renderer is connected to the exact
current typed lifecycle report as opt-in `include_original_pr_pure_sections`
with `source_pr_pure_sections`. It derives five separate fragments from the
sealed current candidate/ordered member identity, fixed original display
settings, version/target distinctions and note facts. The expected source
fixture is reference evidence only, not a production renderer input. The
previous presentation and ordinary operation/held result are unchanged.

## Actual native gate

Verified production checkout
`c957c8161f47a1005c22c89893413cff249f5892e7d89c11cbcccf1d5bc4f4f0`.
Official Rust 1.101.0, private target, locked offline dependencies, jobs=1,
no incremental/debug info, mold; official Cargo runner four test threads.

- `cargo fmt --all -- --check` pass.
- Exact ordinary test collection 60 passed, 0 failed, 0 ignored, 0 measured,
  0 filtered, 453.26s. The new pure section test checks all 69 ordinary cases
  and 155 ordered retained occurrences and native ordinals, ten held cases
  / thirteen held members, and exact old opt-in presentation/ordinary wire.
  Compact source-only Cargo expectations at
  `tests/support/original_combined_pr_pure_sections_cases.json`, SHA-256
  `d21cc867a3374f987e25eb1becd2ad94abb0ea2c83d163a4e3d8f2cab7e857df`,
  independently derived from the pinned source gzip, not native output.
- Strict lib/bin/test Clippy `-D warnings` passed 1m11s; debug build passed.
- Independent native CLI comparator with fresh binary and actual pinned
  source fixture exited 0: six snapshots; every five-fragment string,
  source policy setting, ordered member identity + separate native ordinal
  matched exactly for 69 branches / 155 occurrences. Held ten branches /
  thirteen occurrences have no native section. Existing lifecycle and
  presentation wire after removing the new optional section exact. No
  external operations; full static body checked = false.
- Durable new archive `c-evidence/pure-pr-sections-c957c816/renovo.gz`,
  14,962,758 bytes, gzip SHA-256
  `b094b9fc7ac102cafc79c7f8ec9067b2c86ae72b2cfeec05efe2b0b862ac7ab3`;
  original/restored SHA-256
  `de94328186b58bb4ccfcd67ca277453f73492db545f4b69ddd4a7e6dc519dd95`.
  Bytewise cmp passed, ordinary/Clippy/debug/independent/hash logs retained
  alongside. Own private compiler target cleaned 664.0 MiB.

This does not establish the full static body (separate held extension),
PR warnings, release/changelog enrichment, actual badges, approval,
runtime, worker, artifact or platform operation. All fragments are inert
read-only presentation, including the checkbox text and source automerge
phrasing, not authorization or a provider request.
