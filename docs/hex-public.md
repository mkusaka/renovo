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

## Observed native results

[Independent CLI record](ordinary-reference-evidence/independent-c94d71b1-hex-public.json)
SHA-256 `418aa3f459ea008200ab195bf9ff6646adb60d640fae7a0719e59b3050dd38b8`.

The full historical public response matched all 20 ordinary source
decisions: ten for Mix and ten for Rebar. The CLI ran 20 plans,
16 byte-exact manifest patches and 20 fresh plans. No fresh plan
selected a ready update. An independent repeat of `mix-older`
changed only the quoted requirement `2.4.2` to `== 2.5.1`.
The four pending observations after replanning belong to the
source only; this does not establish CLI pending reporting.

Supplied metadata and labels made different choices in 4 of the
20 cases. This compares input modes, not binary revisions. The
label-only input lacks the source’s implicit 30-minute buffer.
At second `1583421856`, both managers selected `== 2.5.2` with
labels alone in the one-day `before` and `older` cases. With the
public observation the former had no ready change and the latter
selected `== 2.5.1`. The same legacy requests matched on both
binaries: 58 label stdout pairs and two inventory pairs. Both
inventory commands still included all 20 labels.

The 18 prior profiles matched on 1,598 further stdout pairs: 983
for the eight npm profiles, 396 for GitHub releases, Node, setup
actions, asdf and PyPI, 93 for Cargo sparse, 51 for HTML and 75
for Helm. The last 75 include 33 supplied-index commands, 34
label commands and eight inventory commands after moving Helm’s
fractional-time conversion into a shared helper. The 3,376 total
CLI invocations include one additional previous HTML inventory
command and the three-command repeat above. The comparison
measures output equivalence, not speed or live registry behavior.

The first old inventory command returned a list. The independent
comparison initially used its plan-object reader and stopped before
a selection comparison. Its empty output and stderr were preserved
(stderr SHA-256 `4677026588534fc0b5380dbb1e7aee2f501eb2dd0e2523bfb84932a00c9c1f6c`).
Only the comparator changed in `de3cd600e9995d0b8d7083aed4310735ae2838026e4d6790912364b36a44ad67`.
The two inventory commands now require exactly the expected array,
with no stderr. The same retained binaries and inputs ran the full
comparison. The total above excludes the first unparsed command.

* Candidate `c94d71b1fd3d4e45339ed15c197a62a9d9d448385d45f4d4fd5172634e8fb8ff`,
  source tree `470530a3db7e5866d322db8ed40a954f57afcd4f81d4543805107c7cd0220c49`,
  debug CLI SHA-256 `a0c9cb694eb15d836a991bd7ade62646dafd5255958325279d447a9af9063940`,
  gzip SHA-256 `cfbcb9e7b3858d0af1926f9a412a39bdd5c010ab3558dbb06d290f1df69d1256`.
* Baseline `93cf84956bf2dc0134a036c25ec97d551fc14ffd3f4a6bb40acdaa7d3971bc26`,
  source tree `88a7d939114936fd55478d665406167c35cd98eac9ee56b92fe6dad9e46c31b8`,
  release CLI SHA-256 `f4fc804a491761c24263bf362467ba35807607d44361c20c5eb537c48db6b030`,
  gzip SHA-256 `b65c39d3a82b86f9abfddd9a8eb3ded650379a57cf02eaaf68908ab409b1eca3`.
* The test run and CLI comparison ran from 2027-01-01T21:04:41Z to 2027-01-01T21:13:04Z.
  Both gzip archives were restored and checked before the comparison.
  The raw record’s `retention` describes that successful byte check
  at capture time. Both temporary archives were missing after
  reconnection. The binaries cannot be recovered from those
  paths; the source, raw results and logs survived the interruption.

Stable Rust 1.101.0, mold, one build job, no debug symbols or
incremental compilation. Formatting and all 113 selected tests in
21 suites passed (zero skipped). The original strict Clippy session
lost its connection at 2027-01-01T21:27:42Z without an observed exit
status. Its incomplete log SHA-256 was
`b31dbbcf1f67222ad1acad7f729f1434912d8084846b6111be875421296e4139`.

After verifying the raw records and the 129 input hashes, only
strict Clippy was rerun, against the same source, using a fresh
target directory. All targets and features passed from
2027-01-01T21:30:47Z to 2027-01-01T21:34:20Z; log SHA-256
`24b60887571abaae4bc5f7034b58de5d68bcaf3187a27ea37858a17b383d60b1`.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features --test hex_public --test hex_literal \
  --test helm_observed --test helm_index --test npm_alias --test planner_alias_ignore \
  --test html_cdnjs --test registry_matrix --test crate_sparse \
  --test cargo_requirements --test planner_cargo_types \
  --test npm_packument --test pypi_project --test planner_current_age --test planner_python_types \
  --test planner_manager_age --test provider_matrix --test asdf_mixed_releases \
  --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```
