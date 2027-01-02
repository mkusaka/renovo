# Offline release selection and read-only review regressions

A ready plan establishes each real group name. Each unavailable
configuration is then submitted independently to `plan` and to
`patch` with that name. Both must return the same expected reason,
exit one and emit no partial JSON. This checks the existing behavior;
it does not change the eligible declarations, profile, or writer.

| Fixtures | New Rust tests | Held configurations | Additional successful patch and replan |
| --- | ---: | ---: | --- |
| npm packument (including Deno) | 6 | 19 | Explicit tilde replacement; zero manager-age buffer |
| HTML cdnjs | 2 | 7 | Preserve an unrelated Markdown document |
| Hex Mix, Rebar | 3 | 10 | Undated candidate without an age gate, once per manager |

The 36 paired holds cover ordinary repository layouts (locks, sibling
manifests, cross-section declarations), missing metadata, unsupported
policies and distinct manager identities. Each is derived from an
existing fixed fixture, not a newly observed upstream response. For
example, an older retired Hex current still receives an update, while
a newer retired candidate remains outside the observed profile. The
same eligible version can be unavailable under an age gate if its
release date is missing. These are local CLI decisions, not registry
or lockfile operations.

## Fixed lookup and review projections

Five other tests invoke the existing read-only CLI directly. The
Hackage tests compare 18 of the 30 preserved Cabal source examples
in `fixtures/pvp-cabal-source-observations.json` with one bounded
constraint and auto/widen semantics: 75 status/changelog rows and
15 literal candidates. They also distinguish a stale response from
a fresh one without release dates and check a widened requirement.
There is no package solver, download, or artifact operation.

The other three tests reuse the two common-current profiles in
`tests/support/original_complete_tree_cases.json` and match the
14 + 6 package/version identities to the 20 frozen npm rows in
`fixtures/best-practices-audit/public-npm-current-sources.reference.json`.
A declared range is not treated as its locked version. Peer and
engine entries remain outside this comparison.

- Metadata: the twelve synthetic timestamp arrangements from
  `scripts/original_metadata_stage_oracle.py` produce 240 judgments
  (160 timestamps, 51 abandoned, 85 not abandoned, 104 unknown).
  These are not live release histories or judgments about the packages today.
- Replacement: none of the twenty original currents has a matching
  literal rule. Separate synthetic examples from
  `scripts/replacement_scope_oracle.py` compare a versioned faker
  rename with the name-only framer-motion rename. Manifest and lock
  inputs are inert text in memory; neither project nor lock is changed.

## Local verification

- Source commit `6e125d18a7cbd6ce69f2ecc7d8368f1d317bfb357d7468d4c1996d89d53b8797`.
- Production tree `6fcc73b2cf080918a47265c1f46da35e0277c6fabf0edd2e7deb628d1b3b2df1`, unchanged from
  `bde43fa6f4a9e63a994b269ba8e4495a4aaa6aaf98165ecafcca81248b28d508`.
- 2027-01-01T22:42:18Z to 2027-01-01T22:49:05Z on rustc 1.101.0 (4fe83d837 2026-12-22).
- Formatting, 34/34 Rust tests (24 npm, five HTML, five Hex, zero
  skipped), a separate 5/5 (two PVP, one metadata, two replacement,
  zero skipped) and strict all-target Clippy passed. Sixteen tests
  are new; 23 are existing. No threshold or coverage profile changed.
  This targeted run does not measure aggregate coverage.
- Input hash-list SHA-256
  `8384d92bfc5278e7f04d8e50a2c9fee260d299c30c69aa455755b6ddda91d1ed`.
- Selector Nextest, review Nextest and Clippy log SHA-256:
  `2197d6bc810aaf01f5f6dd02d780b89552c321a13473c454b60c8424e4f8e862`,
  `036dabc28e8e4cde693f5123a3923495160c667a1b4991e9e77b6b32ed8bf9ad` and
  `8f0aebea347794035bc1f44bff8b972216effba6b2cace108207f7c21d54a86c`.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test npm_packument --test hex_public --test html_cdnjs \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test pvp_review --test original_metadata_stage --test original_replacement_stage \
  --no-fail-fast --test-threads 2
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

## Standalone npm literal and dev pin reviews

These tests distinguish an original range floor from an installed lock,
a lookup current and the release chosen for an ordinary update. A
successful read-only preview does not approve or apply an edit.

- [Literal replacement](../tests/original_literal_replacement.rs): the two
  frozen rule arrays independently reproduce the same ordered 136-rule
  catalog. The [original roots](../scripts/public_replacements_oracle.py)
  have 19 stable declaration floors with no replacement. These exclude
  wildcard peers and the package-manager entry. Separately, the
  [14 synthetic manifests](../scripts/npm_replacement_preview_oracle.py)
  check matched rule indices and decisions, seven exact candidate byte
  comparisons (including CRLF and alias output) and seven holds with
  no candidate. Only the original config text is tested here, not a
  second migration pass or the full synthetic selector matrix.
- [Raw dev pin](../tests/original_raw_pin.rs): the two unchanged root
  profiles use the [six fixed finite cases](../scripts/raw_pin_stage_oracle.py).
  The five dev ranges yield 29 observations, not 30: no advancing
  release can satisfy `^0.0.47`. Seven lookup currents differ from the
  installed lock. All 53 age decisions and 38 intermediate ordinary
  updates were checked. Three unchanged declarations drop out; of the
  35 survivors, five literal floors differ from the selected release.

The 42 local CLI inspections use fixed data. No registry, package manager,
source worker, file edit, branch operation or live release check is involved.

```sh
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test original_literal_replacement --test original_raw_pin --no-fail-fast --test-threads 2
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

Test-only revision `bde97bea3fd58a67148ae1527a9886c8a6933f3e3373abb4fb7d8420378faea9`
shares production tree `6fcc73b2cf080918a47265c1f46da35e0277c6fabf0edd2e7deb628d1b3b2df1`
with `d67cc219dab3066e3e636996a9fd39776066697445579b20822baefd98458df2`.
2027-01-02T00:40:51Z to 2027-01-02T00:46:38Z on rustc 1.101.0 (4fe83d837 2026-12-22):
formatting passed, all five tests passed (zero skipped), strict all-target
Clippy passed. This targeted run does not measure aggregate coverage.

- Input hash list SHA-256: `57dbe26383c568af0fec37d9a99f9334b799864a74b6adad015ca8ed15b412fd`.
- Nextest log SHA-256: `89a94f07a39960bc3fbdaf7e78b92dad88d814ac950a037bc9163c54183cbf90`.
- Clippy log SHA-256: `670bd1fcc1e777a0b0d9d87611baa1681c0be0b5d9075bb17d9c06036cac2fe7`.
