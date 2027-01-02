# Ruby release dates and four literal runtime owners

## Pinned source observation

[Fixed source receipt](../fixtures/ruby-version-index.reference.json),
SHA-256 `a1cd49eabc7a524fd20933f6c6b8b6afa60676307ddda4d59cc5403d13067938`.
The source [driver](../scripts/ruby_version_index_source.py) was run on its
own at `9f6c567a45739a5f4aa1c740c442f2f8b1d8a010e893bd2c881e8cbe92028c0f`
from 2027-01-02T13:21:43Z to 13:22:07Z. It used the verified Renovate
revision `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3,
and the pinned `ruby-version/__fixtures__/releases.html` response
(SHA-256 `d82c292633324ad9f0c793a8569368991c9ff31dc77caeb8d9c32e025a86f3ec`).
The page was supplied in memory; release-note URLs stayed text. This is
an eight-row historical fixture, not the present Ruby release catalogue.

```sh
python3 -B scripts/ruby_version_index_source.py \
  --reference-root /trusted/pinned-renovate --node /trusted/node \
  --verify fixtures/ruby-version-index.reference.json
```

The driver used each pinned manager independently, in a separate temporary
directory with one synthetic, unlocked manifest. The four calls below
were never part of a joint runtime or workspace. Each source dependency
has `depName: ruby`, datasource `ruby-version`, and a stable exact numeric
triple. The distinction between a runtime and a registry package matters.

| File | Manager | Source package | Versioning | Effective auto strategy |
| --- | --- | --- | --- | --- |
| `.ruby-version` | ruby-version | ruby | ruby | replace |
| `.tool-versions` | asdf | ruby-version | semver | replace |
| `.prototools` | proto | ruby-version | semver | replace |
| `mise.toml` | mise | ruby-version | semver | update-lockfile |

Mise reported type `tools` but had **no lockfile** and returned literal
edits, not lock-only changes. The other three reported no type. The Ruby
and SemVer comparators both marked four rows stable: 2.6.0, 2.5.3, 1.8.7
and 1.6.7. The two `-p` levels, `-rc2` and `-preview3` were not stable.
The original release-day cells have no hour or timezone. UTC midnight is
the source reader's normalization, not a claim about publication time.

| Selection with `separateMajorMinor: false` | Current | Observed source result per owner |
| --- | --- | --- |
| current | 2.6.0 | no update |
| latest | 1.8.7 | major 2.6.0 |
| before | 2.5.3 | 2.6.0 pending, no edit |
| zero buffer | 2.5.3 | minor 2.6.0 |
| earlier | 1.8.7 | major 2.5.3, 2.6.0 still pending |
| after | 2.5.3 | minor 2.6.0 |

The age cases use 30 days. Their boundary, including the default 30-minute
buffer, is 2019-01-24T00:30:00Z. Only “after” is evaluated at the boundary;
the earlier cases are one second before it. “Zero buffer” removes those
30 minutes. Each of 24 initial cases and 24 fresh plans made an independent
in-memory read. The source literal updater wrote 16 exact changes. No
replan exposed a further ready edit; eight had a pending candidate.

No Ruby, Bundler, tool manager, project script, live transport, remote
operation or dependency artifact was invoked. Source evidence alone does
not enable a native mode or grant a writer authority.

## Native supplied input

The offline `plan` and `patch` commands accept an optional
`ruby_version_index` next to an empty `releases` map, one file, and
`time.now` in whole seconds. It contains `observed_at`, a `query` with
the source `packageName` from the table above and the registry
`https://www.ruby-lang.org/`, and exactly one `responses` entry mapping
the release-list URL to the archived HTML **string**. The pre-existing
local editor and scheduling key is `ruby-version:ruby` for all four
owners. No registry lookup or runtime installation is implied.

The new reader accepts the observed three-column XML-compatible
`release-list` fragment and validates the dates against the observation
clock. It excludes numbered `-p`, `-rc`, and `-preview` versions under
the default stable policy. An unknown suffix, unreadable date, mixed
manifest, or incorrect source package stops the supplied route rather
than providing a partial answer. The owner syntax and unsupported
configurations remain deliberately narrow: one of the four exact
root-level forms in the source receipt, no lock or sibling, no custom
versioning, and `separateMajorMinor: false`. Release timestamps use
the source's date-only normalization and its default 30-minute buffer.

The [independent native comparison](../scripts/ruby_version_index_native.py)
matched each ready selection, whole edited file and subsequent ready
decision in all 24 cases (64 commands, 16 edits). Pending source
versions are recorded separately; the CLI's reporting of pending states
is not compared. Old normalized label inputs remained byte-identical
across 68 command pairs. A separate synthetic `vX_Y_Z` tag array
confirmed that the standalone `releases ruby-version` inventory did
not change. This legacy inventory is not a release-table reader.

The `before` and `earlier` controls use the same whole-second release
dates but no explicit buffer. The supplied route applies the default 30 minutes;
the old generic wire keeps its historical behavior. Observed selection
differences:

- `.prototools` / `before`: supplied `no edit`, old control `2.6.0`.
- `.prototools` / `earlier`: supplied `2.5.3`, old control `2.6.0`.
- `.ruby-version` / `before`: supplied `no edit`, old control `2.6.0`.
- `.ruby-version` / `earlier`: supplied `2.5.3`, old control `2.6.0`.
- `.tool-versions` / `before`: supplied `no edit`, old control `2.6.0`.
- `.tool-versions` / `earlier`: supplied `2.5.3`, old control `2.6.0`.
- `mise.toml` / `before`: supplied `no edit`, old control `2.6.0`.
- `mise.toml` / `earlier`: supplied `2.5.3`, old control `2.6.0`.

The preceding NuGet project and tool profile also passed 67 pairs
(32 supplied, 34 old-label and one inventory), as did Paket and Cake
across 73 pairs (the same counts plus six explicit Cake bump holds).

```sh
python3 -B scripts/ruby_version_index_native.py \
  --reference-root "$RENOVATE" --binary "$RENOVO" --legacy-binary "$PREVIOUS"
```

## Native verification

The initial run at 2027-01-02T13:38:04Z (commit
`adbd3eb58eaaacfc116faeeedcc70dac68d90accb0bb30719bc3d1840961eaf5`)
passed 38 of 39 tests, including all 24 ready-selection controls.
The mismatched query already held but its diagnostic said “unsupported
supplied Ruby release index”, not the test's expected owner message:
`query.packageName` is checked by the release reader. The correction
changed only that assertion. The sibling-manifest owner expectation,
production tree, source and test inputs were unchanged. Initial test log
SHA-256: `038ce8d0916d9e595ac2aa8c693c64a578d0e31240ab8ba861d1759dfcdae962`.

2027-01-02T13:44:05Z to 2027-01-02T13:47:29Z, official Rust 1.101.0
with mold and one build job: formatting, 39 tests in 7 selected
suites via `cargo test` (none skipped or filtered), strict all-target,
all-feature Clippy and the offline debug build passed. The new gzip
was independently restored and compared byte for byte. The previous
executable is the preceding Paket/Cake build, whose production tree
matches the source-only parent.

- Candidate `f1059e67daa32979b10b9d136f8094fc8e8c82c3992610b98b81ba5eef1f96f5`,
  source tree `6435f623522029dc94313c3073b6cbb4465a080c8f9b43a4c3c26899cdc540f4`,
  binary SHA-256 `c1535e7eed3bdea84d7bdc0015d73e42895d39281cdc814414871864884600bd`,
  gzip SHA-256 `b93c343e4b5a70a7b7947abd0b2b20c87f5fbc400e15c4ce0a39c22c61d15784`.
- Source-only baseline parent `1b51a971b200f7213c764432a679e9b56568b473310beacbd1a02cc5bd043899`,
  source tree `6e396eb35efc3462b05b52f2aab882b7b9962c048771f1ab774e21cae5d6ee59`,
  baseline binary SHA-256 `6c9a826f2f78ca863f6f2d7446ed0ea330ca17cffe98d293583654fc84730707`,
  gzip SHA-256 `46c472271b3c765053b35c004e5ad111f892891e9909b0a5a7cf9a703870c3c6`.
- Cargo test log SHA-256 `83885b1c7771c793541036f11822873e0f64d55f7940cf2d39ebc94b03c85ccf`.
- Clippy log SHA-256 `9bc085687d3ee1d345b790845b836a1ecb706176bf593529386949d5c8edfd1e`.
- Native comparison SHA-256 `f63b1836e228cd38344ae00aa92b930d1751b46fff081ed7631216c53de95959`.
