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
