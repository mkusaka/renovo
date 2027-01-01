# Fixed public Hex JSON for ordinary Mix and Rebar pins

The [existing literal comparison](hex-literal-reference.md) supplies
synthetic release labels. This [source comparison](../scripts/hex_public_source.py)
instead supplies the complete, historical `certifi.json` at the public
Hex JSON boundary. It checks actual manager extraction, the datasource
schema and lookup, a literal edit when ready, and a fresh scan.

The pinned file is 4,476 bytes, SHA-256
`35ed2142688fd2aff5c8da5219fae0a81ae8792a9f9e18424b17586d1ef56e8d`.
Its 20 labels include 19 `inserted_at` timestamps and one undated
version, `0.3.0`. Its retirement note on `0.1.1` is a fixture control,
not a claim about a package's current status. Neither the project
homepage nor package URLs are followed.

Each input contains one direct declaration in the ordinary unlocked
`mix.exs` or `rebar.config` scope. Ten controls per manager cover
the current release, bare and explicit equality, minor and major
upgrades, an older current retirement, and four age decisions. These
use fixed clocks and `separateMajorMinor: false`. A one-day delay for
`2.5.2` compares adjacent whole seconds around the default buffer and
an explicit zero buffer. An earlier eligible version is checked
separately. No age-gated selection requires the undated release.

The worker can only overwrite its two isolated manifest files. No
fetch from a registry, package download, project-code execution, Mix
or Rebar tool, lock generation, remote action, or publication is part
of the comparison. Other registries, aliases, ranges, profiles and
projects with existing locks are outside this scope.

```sh
python3 -B scripts/hex_public_source.py --reference-root "$REF" \
  --node "$NODE" --output "$OUT/hex-public.reference.json"
```

## Observed source decisions

The [full source observations](../fixtures/hex-public.reference.json),
SHA-256 `ea56916c24f224ee8bb84db57b6d64fcc41b1c529310466a002c4f123f47b904`, were
recorded 2027-01-01T20:39:55Z to 2027-01-01T20:40:03Z with Node 24.22.3
and Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`. The two managers
made 40 lookups and 40 in-memory JSON reads for 20 cases, each with an
initial decision and a fresh scan. All 20 normalized release records match the fixture
in order, including the retired current and the missing date.

Mix selected `update-lockfile` and Rebar `replace` as their effective
range strategies. Neither had a lock. Both made the same decisions:

| Starting requirement | Effective age | Result per manager |
|---|---|---|
| `2.5.2` | None | Already current |
| `2.5.1`, `== 2.5.1`, `2.4.2`, `1.2.1`, or retired `0.1.1` | None | `== 2.5.2` |
| `2.5.1` | 88,200 seconds | Pending at second 1583421856; `== 2.5.2` one second later |
| `2.4.2` | 88,200 seconds | `== 2.5.1` while 2.5.2 waits |
| `2.5.1` | 86,400 seconds, explicit zero buffer | `== 2.5.2` at the earlier instant |

The newest release time was `2020-03-04T14:54:16.283Z` at the source's
millisecond precision. Only the quoted requirement changed, including
the explicit equality written for a bare input. Sixteen edits and four
unchanged files left no further ready update. Four fresh lookups still
reported 2.5.2 pending. No other retirement pattern is implied.

```sh
python3 -B scripts/hex_public_source.py --reference-root "$REF" \
  --node "$NODE" --verify fixtures/hex-public.reference.json
```

## Offline snapshot input

Use an unlocked root `mix.exs` or `rebar.config` with one canonical,
unqualified dependency. Use `versioning: "hex"` and
`separateMajorMinor: false`. A declaration may be bare or have one
explicit `== ` prefix. The package and every release label must fit
the existing exact profile. Do not supply other catalogs or publication
times. For ordinary `plan` and `patch`, add a `hex_public` object:

- `observed_at`: UTC seconds, no later than the supplied `time.now`.
- `query`: `packageName`, `registryUrl` (`https://hex.pm`) and the
  corresponding public package API `url`.
- `body`: the complete public package JSON object, not a URL to fetch.

The declared pin, including an older retired current, must occur in
the response. A missing date is not replaced by zero. An undated
older version cannot advance an exact pin; a newer undated candidate
is outside this profile when an age policy applies. A newer retired
candidate is also outside the measured decisions. The planner uses
the source's millisecond precision for age checks, with a 30-minute
buffer unless explicitly changed. This does not alter label-only or
public transport behavior.

The [independent comparison](../scripts/hex_public_native.py) reads
the full historical fixture from the fixed source checkout. The
[ordinary Rust tests](../tests/hex_public.rs) separately use a small
in-memory projection of the observed fields, not a second full body.

```sh
python3 -B scripts/hex_public_native.py --reference-root "$REF" \
  --binary "$BINARY" --legacy-binary "$PREVIOUS"
```

Native verification is pending.
