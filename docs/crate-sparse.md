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

Native sparse verification is pending.
