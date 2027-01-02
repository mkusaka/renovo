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
