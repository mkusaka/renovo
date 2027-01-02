# Offline SDK updates in global.json

The [source comparison](../scripts/dotnet_sdk_index_source.py) uses
the release index and four channel documents archived by Renovate.
Each of eight synthetic root files contains one exact `sdk.version`.
All but `cross` include `rollForward: "minor"`. Text comparison checks
that a ready edit changes the version alone. No SDK, NuGet client,
project code, artifact, lock worker or network request is involved.

## What the source selected

The pinned NuGet manager emitted a `dotnet-sdk` dependency and
constraint. Its datasource was `dotnet-version`, with coercing SemVer,
a `bump` strategy, `separateMajorMinor: false` and no strict constraint
filtering. This manager name differs from Renovo's native `dotnet-sdk`
owner. Retaining `rollForward` in the file is not evidence about how
an SDK host would resolve a build.

The source read channels 7.0, 6.0, 5.0 and 3.1 in index order,
returning 2, 7, 6 and 4 SDK values respectively. Of the 19 values,
11 were stable. Both 7.0 values were prereleases. Each release date
applied to every item in its `sdks` array. For example, SDKs 6.0.401,
6.0.304 and 6.0.109 all had timestamp 2022-09-13T00:00:00.000Z.
Runtime versions and channel hints were not additional SDKs.

| Case | Current | Clock (s) | Effective delay (s) | Ready edit | Fresh pending |
|---|---|---:|---:|---|---|
| current | 6.0.401 | 1663115399 | 0 | None | None |
| cross | 3.1.101 | 1663115399 | 0 | 6.0.401 | None |
| feature | 6.0.109 | 1663115399 | 0 | 6.0.401 | None |
| before | 6.0.101 | 1663115399 | 88200 | None | 6.0.401 |
| after | 6.0.101 | 1663115401 | 88200 | 6.0.401 | None |
| zero | 6.0.101 | 1663115399 | 86400 | 6.0.401 | None |
| earlier | 5.0.408 | 1663115399 | 88200 | 6.0.101 | 6.0.401 |
| shared-date | 6.0.304 | 1663115399 | 0 | 6.0.401 | None |

For a one-day age, the default 30-minute buffer placed eligibility
at 1663115400. The `zero` case explicitly removed just that buffer.
In `earlier`, the source selected 6.0.101 and recorded all three
newer 6.0 SDKs as pending versions. A fresh lookup after applying
that edit still held 6.0.401. None of the eight fresh lookups proposed
a second ready edit at its original clock.

## Evidence and limits

Between 2027-01-02T07:58:07Z and 07:58:14Z the pinned source performed
16 lookups, 80 in-memory response reads and six text edits. The
[recorded inputs and outputs](../fixtures/dotnet-sdk-index.reference.json)
include individual response hashes and have SHA-256
`36f0a6a9de4925cb46d29d9e16552a0ec33b5b91d8dfde30cb0c7780b351d7f7`.

With Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`
and Node 24.22.3:

```sh
python3 -B scripts/dotnet_sdk_index_source.py \
  --node "$NODE" --reference-root "$RENOVATE" \
  --verify fixtures/dotnet-sdk-index.reference.json
```

This is not a live or complete registry. The [public channel
contract](registry-scopes.md#net-sdk-release-channels) still covers a
single approved channel only. There is no index-fetch permission,
runtime selection, installation, lockfile or publication in this test.

## Native input and comparison

Use `dotnet_sdk_index` only with ordinary offline `plan` and `patch`.
The [native comparison](../scripts/dotnet_sdk_index_native.py) shows
the full request. It supplies `observed_at` (UTC seconds), `query`
(`packageName: "dotnet-sdk"` and the original `registryUrl`) and
`responses` (all five bodies keyed by their recorded URL). A separate
`time.now` fixes the decision clock. Start with empty `releases` and
no publication-time overrides. The existing public broker remains a
single-channel operation, not an index reader.

The accepted shape has one root `global.json` with one stable SDK pin
and optional `rollForward: "minor"`. The index names four channels;
the supplied pages must cover exactly those channels. The single-channel
identity checks still apply. Publication days come from `release-date`
at midnight UTC, shared by every SDK in that release. Numeric versions
are eligible; observed previews and RCs are not. A partial page set or
missing release day is held before selecting a version. Neither release
notes nor download URLs are opened.

Explicit requests to include unstable versions remain outside this
profile. The source used the manager's default `bump` choice. Do not
provide an explicit `rangeStrategy` or a different versioning scheme.
This comparison does not cover every SDK setting, SDK resolution,
other .NET releases, or the source's pending-status display.

```sh
python3 -B scripts/dotnet_sdk_index_native.py \
  --binary "$RENOVO" --legacy-binary "$PREVIOUS" \
  --reference-root "$RENOVATE"
```

All eight initial plans matched the source's ready selections. All six
patches matched the exact source text, and all eight fresh plans
had no further ready change (22 CLI calls). This includes the older
eligible SDK for `earlier`. The prior wire was checked separately:
23 label-only and 4 channel-inventory output pairs were unchanged.
The legacy label input does not add a default 30-minute buffer. For
`before` and `earlier` it therefore selected 6.0.401 in both builds,
where the supplied metadata selected no edit and 6.0.101 respectively.
The adjacent Jenkins plugin comparison also preserved 46 output pairs:
21 supplied, 23 label-only and 2 inventories.

## Native build evidence

The run started at 2027-01-02T08:10:34Z on official Rust 1.101.0
with mold and one build job. Formatting, 32 tests in 6 selected suites
(`cargo test`, none ignored or filtered), strict all-target/all-feature
Clippy and the offline debug build passed. The archived candidate
was restored and compared byte for byte to the compiled executable.
The earlier executable was independently restored and verified.

The baseline is the preceding Jenkins plugin debug build with the same
production tree as the source-only parent.

- Candidate `90ab9affc6eeb2ec0b2a36f65fb267c688cf55609f9d9bbb602a1685cca35a1e`,
  source tree `2520662922ad76ce852f66892cd06d7d9af21bf78becaf9604a907bdc5a2906d`,
  binary SHA-256 `85b1ed2691e05d8618d5fe9b3024c961d0bae91c4d4df8f77a9bdd7b4fc0afa7`,
  gzip SHA-256 `be9ffc0342b35264cabafab5c3f47d395b4586a5c3b0fe29e6e440a90bbb2ccd`.
- Source-only base `56b4d67a259a9d628cbf6687b5abbf62955bc16036743d1df1a994d7fccaf124`,
  source tree `35758edfa14db853be21661ad11851dde557f14af8f84dc260a5b17f52cc5eb1`,
  baseline binary SHA-256 `afc79e89ac467e252ea76fcb4052d981d3c8287e9693ca69274ab33511691b7e`,
  gzip SHA-256 `5675043b1bdbd36098bf0b641dc56b309388f85bb010e064aaf2a6f29a088006`.
- Cargo test log SHA-256 `4c72010bc95aff144a42cbfb777046190f0267be2393bfb3ed40da801ca04380`.
- Clippy log SHA-256 `ac50000cb4ca5a47dc9dac3b8f3cfc95b3f3194c0f98d3863372a71262395f8c`.
- Native comparison SHA-256 `79ac47cbed3354cd09b67b7267f92b909f6527b5522821b7b13b01331c32991b`.
