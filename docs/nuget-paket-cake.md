# Paket and Cake with a supplied NuGet V3 registration

A bare number means different things in these two manifests. The
[pinned comparison](../scripts/nuget_v3_registration_source.py) observed
each owner in its own temporary directory, with no lock or project data.

| File | Declaration | Observed source policy |
| --- | --- | --- |
| `paket.dependencies` | `nuget NUnit 2.6.1` | The default Main group, dependency type `dependencies`. Paket treats this as a single exact version. The configured `auto` resolves to `update-lockfile`, but the observed edits change the declaration and never run a lock worker. |
| `build.cake` | `#addin nuget:?package=NUnit&version=2.6.1` | The bare version is a NuGet lower bound, not an exact constraint. These cases explicitly set `rangeStrategy: "bump"`. They do not establish Cake's default behavior. |

Each case disables major/minor separation. The inputs are synthetic:
NUnit is a package in the fixed index, not a claim that it works as a
Cake addin. No Cake script, Paket, SDK, restore or build runs.

## What the source did

The source read the same [three fixed metadata responses](nuget-v3-registration.md)
for both owners. Each lookup reads the service index twice, once for
registration and once to locate the package metadata. It also reads
the inline registration and the NuSpec, all in memory.

Both owners made the following decisions. With a one-day minimum age
plus the default 30-minute buffer, 3.12.0 becomes eligible at
1557968068.390 UTC seconds. The editor changes only the version.

| Condition | Input | Ready edit | Pending on fresh scan |
| --- | --- | --- | --- |
| Current | 3.12.0 | None | None |
| No age rule | 2.6.1 | 3.12.0 | None |
| Clock 1557968068 | 2.6.2 | None | 3.12.0 |
| Clock 1557968069 | 2.6.2 | 3.12.0 | None |
| Clock 1557968068, zero buffer | 2.6.2 | 3.12.0 | None |
| Clock 1557968068, older pin | 2.6.1 | 2.6.2 | 3.12.0 |

No fresh scan had another ready edit. Pending values here are source
observations; the comparison does not establish native reporting parity.

## Reproduce

With Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`
and Node 24.22.3, run the existing project and tool check **first**:

```sh
python3 -B scripts/nuget_v3_registration_source.py \
  --node "$NODE" --reference-root "$RENOVATE" \
  --verify fixtures/nuget-v3-registration.reference.json
python3 -B scripts/nuget_v3_registration_source.py --owners paket-cake \
  --node "$NODE" --reference-root "$RENOVATE" \
  --verify fixtures/nuget-paket-cake.reference.json
```

The first command reproduced all 12 original cases byte for byte
from 2027-01-02T11:51:06Z to 11:51:19Z, SHA-256
`18984646d394524d43509eafc97f61ee3f4c057327976a78120cd61ddeb85f11`.
The second finished at 11:51:30Z with 12 new cases, 24 lookups,
96 in-memory reads and eight edits. The [new fixed record](../fixtures/nuget-paket-cake.reference.json)
has SHA-256 `e9463cb82ded05ac9e22c55e5c57b8ec10ffdba24258180a8b3d228f579e1477`.

These are single-owner, supplied metadata observations. They are not
live registry, multi-group, runtime, lock or publishing evidence.

## Native supplied metadata

Use the [same supplied NuGet receipt](nuget-v3-registration.md) with a
single root file and no lock. The planner accepts just one bare
`nuget NAME VERSION` line in `paket.dependencies` or one
`#addin nuget:?package=NAME&version=VERSION` in `build.cake`.
Both use the release dates and eligibility policy above. The Cake
route additionally requires an explicit `rangeStrategy: "bump"`.
The strategy is consumed only for this verified owner. No general
range handling or ordinary flat-label behavior changes.

The [native comparison](../scripts/nuget_v3_registration_native.py)
matched all 12 decisions, eight literal edits and fresh ready scans
(32 commands). A Paket group or lock, a Cake `#tool` directive and
Cake without explicit bump are separate ordinary hold tests.

For the old flat-label form, the explicit Cake bump still returns
the existing unsupported-config error in six pairs. Without that
explicit strategy the old label inputs remained byte-identical
across 34 command pairs, as did the standalone inventory. These
controls use whole-second publication dates, not the source clock.
They are not an alternative source of truth. In particular the Cake
control also omits the explicit strategy, so these comparisons alone
do not isolate the effect of sub-second timing.

Observed selection differences from those old controls:

- `paket.dependencies` / `before`: supplied `no edit`, old control `3.12.0`.
- `paket.dependencies` / `earlier`: supplied `2.6.2`, old control `3.12.0`.
- `build.cake` / `before`: supplied `no edit`, old control `3.12.0`.
- `build.cake` / `earlier`: supplied `2.6.2`, old control `3.12.0`.

The prior project and tool cases passed separately across 67 pairs
(32 supplied, 34 normalized and 1 inventory).

To verify both with local executables and the pinned checkout:

```sh
for owners in project-tool paket-cake; do
  python3 -B scripts/nuget_v3_registration_native.py --owners "$owners" \
    --reference-root "$RENOVATE" --binary "$RENOVO" --legacy-binary "$PREVIOUS"
done
```

## Verification

The run started at 2027-01-02T12:02:30Z on official Rust 1.101.0
with mold and one build job. Formatting, 35 tests in 6 selected suites
(`cargo test`, none ignored or filtered), strict all-target/all-feature
Clippy and the offline debug build passed. The archived candidate
was restored and compared byte for byte to the compiled executable.
The earlier executable was independently restored and verified.

The baseline is the preceding FVM debug build with the same
production tree as the source-only parent.

- Candidate `d01f09dac9c918dcf9113b549ef341ffc06da04f8e33f4c427fcd16948239def`,
  source tree `6e396eb35efc3462b05b52f2aab882b7b9962c048771f1ab774e21cae5d6ee59`,
  binary SHA-256 `6c9a826f2f78ca863f6f2d7446ed0ea330ca17cffe98d293583654fc84730707`,
  gzip SHA-256 `46c472271b3c765053b35c004e5ad111f892891e9909b0a5a7cf9a703870c3c6`.
- Parent `6df6e17f02c81e5ce378a36c862f177610b44c8d1c88f9453700fa4659365ade`,
  source tree `270ce3bec0567ccf7255a560434fde9f2a6616e8cabb92317ff0a8416f456b73`,
  baseline binary SHA-256 `fc1fea1b7bc8ecf2eab958ef456159f299f65cf8d2de4064751b4e8340d146f7`,
  gzip SHA-256 `84dbd057a946ddb379f63659ec7395b95aad1d93fb992b4cbbee5556212fa0da`.
- Cargo test log SHA-256 `50393f50d800b5c37b079f07980be26b030b3d2b834735b7e14e8373430351fb`.
- Clippy log SHA-256 `730a2996bbf0016f0025312e1f2a15b4dc327be26a046d534893541bff47a54c`.
- Native comparison SHA-256 `54158f0f752ecf27b86e2c40ab7cd20743e5ec2841cca7fac835b4842ff0fc6e`.
