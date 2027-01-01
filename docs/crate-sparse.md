# Cargo sparse releases in an unlocked root manifest

## Fixed Renovate observation

[Source comparison](../fixtures/crate-sparse.reference.json),
SHA-256 `7003b48d3eb2861ab2a3dec6e11559a81ebf24f24ee6b76c52cecfcbf5d1b90b`,
captured by [the source driver](../scripts/crate_sparse_source.py) on
2027-01-01 15:28:21–15:28:30 UTC. The source revision is
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`. Node 24.22.3 ran only
the pinned Renovate modules. The single-dependency Cargo.toml examples,
clocks, and download-only registry configuration are controlled inputs.
The index records are the original amethyst and sentry sparse fixtures,
not live registry data. This is not a Cargo solver or lockfile test.

The first attempt at `a6c1d4a1` stopped before the first fixture read
by the adapter. The harness expected the trailing slash in the registry
default. The lookup trims it before calling `getReleases`.
`9d3061cd` corrected only that identity check to
`sparse+https://index.crates.io`. The same HTTP fixture URLs, inputs
and output checks were used. The initial error log's SHA-256 is
`cfef6ff473a89295f516bcd193b201f9242eb5fc9ec220b26218e3a9cc855bdb`.

```sh
python3 -B scripts/crate_sparse_source.py --reference-root "$REFERENCE" \
  --node "$NODE" --verify fixtures/crate-sparse.reference.json
```

The worker extracted each declaration, ran the real crate adapter and
ordinary update lookup, applied a ready literal change with the source
auto-replacer, then re-extracted and looked up the result. The full
index text and a projection retaining only name, version, yanked,
publication time and Rust version gave identical observations. The 12
examples used 48 lookups: two scans and two representations per example.
Each lookup consumed two local responses (index text and config), for
96 responses. No request was sent. Six manifests changed; none had
another ready edit after the fresh lookup.

| Source cases | First ready manifest change |
|---|---|
| amethyst `=0.9.0` and `0.9.0` | `=0.10.0` and `0.10.0`, respectively |
| amethyst `=0.10.0`, `0.10.0` and `=0.10.1` | None |
| sentry `=0.1.0` without an age rule | `=0.1.2` |
| sentry `=0.1.0`, one second before / at the boundary | `=0.1.1` / `=0.1.2` |
| sentry `=0.1.1`, one second before / at the boundary | None / `=0.1.2` |
| sentry `=0.1.2` and `0.1.0` | None |

The amethyst index has 19 releases without publication times. The
adapter marked 0.10.1 deprecated because its row is yanked and recorded
a Rust constraint of 1.60.0. The comparison did not run Rust constraint
resolution. The clean update stopped at 0.10.0; a pin already at 0.10.1
was not moved backward. No age rule was applied to undated records.

All three sentry records carry publication times. Version 0.1.2 was
published at 2016-05-29 18:29:40 UTC. A one-day rule and the default
30-minute buffer put its boundary at 2016-05-30 18:59:40 UTC. At
18:59:39 the source chose 0.1.1 from 0.1.0 with 0.1.2 waiting. Both
fresh lookups still at 0.1.1 at that time had a pending 0.1.2. The
bare 0.1.0 requirement already resolved to 0.1.2, so there was no
manifest edit. This is not evidence of a resolved Cargo.lock.

## Offline input

For ordinary `plan` and `patch`, set the configuration string to
`{"versioning":"cargo"}`. Keep `releases` empty and supply `time.now`.
The following illustrates the optional input field; `body` is the actual
line-delimited text, not a JSON array. Replace the illustration with the
complete dated or undated catalog. [The replay](../scripts/crate_sparse_native.py)
builds all 12 requests from the recorded inputs.

```json
{
  "crate_sparse": {
    "crate:sentry": {
      "observed_at": 1464634779,
      "query": {
        "packageName": "sentry",
        "registryUrl": "sparse+https://index.crates.io",
        "url": "https://index.crates.io/se/nt/sentry"
      },
      "config": { "dl": "https://static.crates.io/crates" },
      "body": "{\"name\":\"sentry\",\"vers\":\"0.1.0\",\"yanked\":false,\"pubtime\":\"2016-05-20T17:24:17Z\"}\n"
    }
  }
}
```

The observed scope is a root, unlocked `Cargo.toml` with a package
name/version and one dependency string. The index name uses the
four-or-more-character lowercase path. Versions are stable numeric
triples; the declaration is bare or starts with `=`. The existing Cargo
planner retains its implicit-caret rule for bare versions. A release
age requires dated records. The 30-minute buffer is a default for the
supplied index, not a new default for label-only planning. The normal
explicit buffer, including zero, still takes precedence.

No new resolver or registry transport runs. Table dependencies, aliases,
other declaration sections, package rules, range overrides, additional
indices, alternative sources, workspace manifests and locks are outside
this input mode. Rust constraints do not authorize an MSRV decision.
The comparison covers ready literal changes, not pending explanations,
resolution or branch and publication commands.

```sh
python3 -B scripts/crate_sparse_native.py --binary "$BINARY" \
  --reference-root "$REFERENCE" --legacy-binary "$PREVIOUS"
```

## Native comparison

[Independent CLI record](ordinary-reference-evidence/independent-35d74488-crate-sparse.json)
SHA-256 `8d0a7f09c593d31b04ed40a55a551e5f6ad1c06edafedacb3167b3a2264c3197`.

All 12 plans matched the ready source edits. The six patches preserved
comments and end-of-file newlines, and the fresh plans were empty.
Compact and original records gave the same stdout for each of 30
commands. The source still marked 0.1.2 pending in two fresh scans;
the CLI reports only ready changes. A separate native
check showed an explicit zero buffer made 0.1.2 ready one second
before the default boundary at the 0.1.1 pin.

The old and new binaries agreed on 31 pairs of label-only commands and
two inventory pairs. The inventory returned 18 amethyst labels and
three sentry labels, excluding amethyst 0.10.1. Differences between
sparse input and label-only input are not binary regressions:

* `fallback-before`: supplied `=0.1.1`, labels `=0.1.2`.
* `last-before`: supplied `unchanged`, labels `=0.1.2`.

Prior ordinary profiles provided 1,267 more matching command pairs:
871 for npm and Deno, 396 for GitHub releases, Node, setup actions,
asdf and PyPI. The entire comparison ran 2,663 CLI commands, including
a separate plan, patch and fresh lookup of the 0.1.0 fallback.
This is a functional comparison, not a performance result.

* Candidate `35d74488f635d93bea6b9192a8ceaf9183de569987cdb394423f5a14dcb4dfd0`,
  source tree `cfee2dc5511808861a0cece5ed5e63435c58bccaf1084ac07e2288a6d9623f0e`,
  debug CLI SHA-256 `8202cc1d1a9f8f8048da1e7f9aa9bc50e1899953b22f50f8c6ed170c2bb15b73`,
  gzip SHA-256 `84bb9f4401634925ee48f90ab7d5d8b52e35b86186a68135db95ce82193fd392`.
* Baseline `cf88638947a092cffba193cc9b08d96aca1eddae526e435029e882f32c45a0f7`,
  source tree `87e2f68662ffb202b5f898a265067fee5d0c53e2bfff62a5e58cd3214dcfc0a2`,
  release CLI SHA-256 `b05909f3a1a348f43384305e1336d3a9d88200a6742573b53dcf1883659bb641`,
  gzip SHA-256 `f71a8ead45d941fda25731e74051335a423535ca28fc04f7530fae00c4db6f75`.
* Both archives were restored and compared byte for byte. The
  candidate was rechecked after compiler cleanup. The native gate
  ran from 2027-01-01T15:52:14Z to 2027-01-01T16:01:12Z.

Stable Rust 1.101.0, mold, one build job, no debug symbols or
incremental compilation. Formatting, 78 selected tests in 13 suites
(none skipped) and strict all-target Clippy passed.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test crate_sparse --test cargo_requirements --test planner_cargo_types \
  --test npm_packument --test pypi_project --test planner_current_age --test planner_python_types \
  --test planner_manager_age --test provider_matrix --test asdf_mixed_releases \
  --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```
