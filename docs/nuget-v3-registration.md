# Offline package updates from a NuGet V3 registration

The [source comparison](../scripts/nuget_v3_registration_source.py)
uses Renovate's service index, inline NUnit registration and NuSpec
fixtures. Each lookup reads the index and registration, then the index
and the NuSpec for 3.12.0. All four reads use in-memory responses.
The package is real; both single-owner manifests are synthetic.
Using NUnit in a tool manifest tests its text format, not whether
NUnit can be installed as a tool.

## What the source selected

Renovate identified both owners as `nuget`, with its manager's
`bump` strategy, `separateMajorMinor: false` and both unstable and
deprecated releases ignored. The XML `PackageReference` is a bare
lower bound, not an exact range. It uses NuGet versioning, which
accepted all six labels. The version in `dotnet-tools.json` is an
exact SemVer: it excluded both four-part labels before selection.

The source retained the listed 2.5.7.10213, marked unlisted
2.6.0.12051 as deprecated without using the 1900 sentinel as its
release date, and normalized 3.12.0+build-632 to 3.12.0. The remaining
labels are 2.6.1, 2.6.2 and 3.0.0-alpha. Neither owner selected the
prerelease. Each produced these six decisions:

| Case | Current | Clock (s) | Delay (s) | Ready edit | Fresh pending |
|---|---|---:|---:|---|---|
| current | 3.12.0 | 1557968068 | 0 | None | None |
| latest | 2.6.1 | 1557968068 | 0 | 3.12.0 | None |
| before | 2.6.2 | 1557968068 | 88200 | None | 3.12.0 |
| after | 2.6.2 | 1557968069 | 88200 | 3.12.0 | None |
| zero | 2.6.2 | 1557968068 | 86400 | 3.12.0 | None |
| earlier | 2.6.1 | 1557968068 | 88200 | 2.6.2 | 3.12.0 |

Publication at 2019-05-15T00:24:28.390Z plus one day and the
default 30 minutes gives 1557968068.390 seconds. Truncating that
fraction would incorrectly admit the update in `before`. With the
buffer explicitly zeroed, the same clock permits the edit. In
`earlier` a ready patch precedes the pending major. No fresh lookup
proposes a second ready edit.

## Evidence and limits

From 2027-01-02T09:08:52Z to 09:09:04Z the pinned source completed
24 lookups, 96 in-memory reads and eight literal edits. The
[fixed responses, inputs and outputs](../fixtures/nuget-v3-registration.reference.json)
have SHA-256 `18984646d394524d43509eafc97f61ee3f4c057327976a78120cd61ddeb85f11`.

With Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`
and Node 24.22.3:

```sh
python3 -B scripts/nuget_v3_registration_source.py \
  --node "$NODE" --reference-root "$RENOVATE" \
  --verify fixtures/nuget-v3-registration.reference.json
```

This is a fixed metadata comparison, not a live registry or complete
catalog. It does not exercise SDK or project execution, package
downloads, restore, central package management, locks or publication.
