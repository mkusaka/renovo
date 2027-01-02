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

## Renovo input

Pass a single root manifest, its policy and clock to `plan` or `patch`.
Supply `nuget_v3_registration` separately from raw labels. For example,
from the repository root with a locally built CLI in `$CLI`:

```sh
python3 - <<'PY' | "$CLI" plan
import json
from pathlib import Path
record = json.loads(Path("fixtures/nuget-v3-registration.reference.json").read_text())
case = next(c for c in record["records"]["App.csproj"]["cases"]
            if c["label"] == "earlier")
print(json.dumps({
    "files": {case["file"]: case["manifest"]},
    "config": json.dumps(case["config"]),
    "time": {"now": case["now"]},
    "releases": {},
    "nuget_v3_registration": {
        "observed_at": case["now"],
        "query": {"packageName": record["package_name"],
                  "registryUrl": record["registry"]},
        "responses": record["responses"]
    }
}))
PY
```

The supplied form uses the existing `nuget` and `dotnet-tools`
manifest editors. It identifies the service endpoints offline,
checks registration ownership and the NuSpec identity, and gives
the release-age planner only listed, stable, three-part versions.
It rounds a positive UTC millisecond fraction up once to the first
eligible whole-second tick. On the XML path, a listed four-part
version that could advance the floor makes this comparison
unsupported. The tool path excludes four-part versions entirely.
Partial pages, missing dates on listed entries, extra owners and
lockfiles do not provide a plan through this input.

The ordinary `releases nuget` inventory still takes a `versions`
array. Raw-label mode, projected defaults and CPM do not acquire a
NuGet registry client or a different range strategy through this option.

## Independent native check

[The CLI comparison](../scripts/nuget_v3_registration_native.py)
matched all twelve first and fresh ready decisions and all eight
edited manifests byte for byte. The 32 supplied calls comprise
twelve plans, eight patches and twelve replans. Pending labels above
come from the original worker; native pending diagnostics were not
compared. The ordinary tests also checked the same recorded tool
observation on consecutive ticks and held unsupported inputs on
both planning and patching.

The preceding executable and the candidate produced identical
stdout on 34 flat-label calls and one inventory call. The flat
control supplied three stable labels and integer timestamps without
the manager's default buffer. It selected 3.12.0 for both `before`
and `earlier` in both files. Those four differences **between
input modes** remain intentional. The separate global.json checks
matched across 49 command pairs: 22 supplied, 23 flat and four
channel inventories.

```sh
python3 -B scripts/nuget_v3_registration_native.py \
  --reference-root "$RENOVATE" --binary "$CLI" --legacy-binary "$BASELINE"
```

The run started at 2027-01-02T09:19:02Z on official Rust 1.101.0
with mold and one build job. Formatting, 32 tests in 6 selected suites
(`cargo test`, none ignored or filtered), strict all-target/all-feature
Clippy and the offline debug build passed. The archived candidate
was restored and compared byte for byte to the compiled executable.
The earlier executable was independently restored and verified.

The baseline is the preceding global.json SDK debug build with the same
production tree as the source-only parent.

- Candidate `5c76e1b9b4d9fc87db8b6e354eb67c69ee4e2404619c49a7fb6c1cb8ce81a0be`,
  source tree `b22b9b3e17074f3780a4e9fb6ecea0f6a693acc4e0e79bc7698152952d657786`,
  binary SHA-256 `c0ff6620286a0fa6a6341bc2941ade80f769e4b31701101ba207872ad512fec5`,
  gzip SHA-256 `ed5d98fc82f8ddc8792c54a7c5647c7689b3c4b601364ce46d85978ea3441d5f`.
- Parent `f16c640a098ebf17bd29852d67f880d577841dfab2ede62f4e59752cbb9b938b`,
  source tree `2520662922ad76ce852f66892cd06d7d9af21bf78becaf9604a907bdc5a2906d`,
  baseline binary SHA-256 `85b1ed2691e05d8618d5fe9b3024c961d0bae91c4d4df8f77a9bdd7b4fc0afa7`,
  gzip SHA-256 `be9ffc0342b35264cabafab5c3f47d395b4586a5c3b0fe29e6e440a90bbb2ccd`.
- Cargo test log SHA-256 `d6f15a0f1bc07d81ce6bd70f8f7980952b98027683698438c4171fb5ab295cc0`.
- Clippy log SHA-256 `77bef3a220abfab55386bb375370d17f05cc0f0841f23771596a766721dbe25a`.
- Native comparison SHA-256 `4fef751b91b790468684611dc9d3dc6c9a534da5a1f09f47bc6f16129ba4e023`.
