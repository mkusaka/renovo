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
