# RubyGems: one exact Gemfile or gemspec declaration

The [offline source comparison](../scripts/rubygems_literal_source.py)
reads the upstream example at `lib/modules/datasource/rubygems/index.spec.ts`
(SHA-256 `e4063811396cf5cfe6d97e01913743137d18d74f8d0748fa3b8351dcffc34b07`).
This is synthetic test data, not a registry snapshot. The three bodies
are a single-package compact index, the V1 version list with creation
dates for 1.0.0, 2.0.0 and 3.0.0, and an empty V1 gem metadata object.
The day-only dates correspond to UTC midnight.

Each manager receives its own temporary root. One contains a Gemfile
with an explicit public source and a single exact `gem` declaration.
The other contains a `sample.gemspec` with a single runtime
`add_dependency`. The source keeps the quotes. Its `auto` strategy
resolves to `update-lockfile` for these managers, but neither input
contains a lock and neither produced a lock-only change.

## Pinned source observations

| Manager | Case | Start | Epoch seconds | Delay (s) | Decision | After |
|---|---|---|---:|---:|---|---|
| Both | current | 3.0.0 | 1672619399 | 0 | Current | No edit |
| Both | latest | 1.0.0 | 1672619399 | 0 | 3.0.0 | 3.0.0 |
| Both | before | 2.0.0 | 1672619399 | 88200 | Pending 3.0.0 | No edit |
| Both | after | 2.0.0 | 1672619401 | 88200 | 3.0.0 | 3.0.0 |
| Both | zero | 2.0.0 | 1672619399 | 86400 | 3.0.0 | 3.0.0 |
| Both | earlier | 1.0.0 | 1672619399 | 88200 | 2.0.0 while waiting for 3.0.0 | 2.0.0 |

Each case disables `separateMajorMinor`. The effective delay includes
the implicit thirty-minute buffer when the minimum age is positive
and no different buffer was specified. After any eligible edit, the
source performs a fresh scan of the resulting bytes.

The [captured observations](../fixtures/rubygems-literal.reference.json)
use Node 24.22.3 and Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
The original local run (2027-01-02T03:40:46Z to 03:40:59Z) and the fresh
post-recovery run (2027-01-02T04:41:31Z to 2027-01-02T04:41:47Z) produced the same
SHA-256 `c4b1a4868e5e5187d4af0b8b52f27fb95e6ef3d1d216615f71fdc4513ad9ea31`.
Only the newly observed file is included. Its counts are 12 initial
lookups, eight edits, 12 fresh scans and 72 in-memory response reads.

```sh
python3 -B scripts/rubygems_literal_source.py \
  --node "$NODE" --reference-root "$RENOVATE" \
  --verify fixtures/rubygems-literal.reference.json
```

Excluded: platform variations, incremental refresh, removals, live
requests, Ruby or package-manager execution, project code, downloads,
lock operations, staging or publication.

## Supplying a snapshot to Renovo

The optional `rubygems_literal` input connects the three response bodies
to ordinary offline `plan` and `patch`. Supply the public registry base
and exact package name under `query.registryUrl` and `query.packageName`,
the observation time as epoch seconds under `observed_at`, and the three
bodies in `responses`, keyed by their full URLs. The request clock is
`time.now`; do not supply independent labels or publication times.
For example, print the complete Gemfile input directly from the witness:

```sh
python3 -B - <<'PY'
import json
from pathlib import Path
d = json.loads(Path("fixtures/rubygems-literal.reference.json").read_text())
case = next(c for c in d["managers"]["bundler"]["cases"] if c["label"] == "earlier")
print(json.dumps({
    "files": {"Gemfile": case["manifest"]},
    "config": json.dumps(case["config"]),
    "time": {"now": case["now"]},
    "releases": {},
    "rubygems_literal": {
        "observed_at": case["now"],
        "query": {"packageName": d["package_name"], "registryUrl": d["registry"]},
        "responses": d["responses"],
    },
}))
PY
```

Pass this JSON on stdin to `renovo plan`, then to `renovo patch <group>`
with the group's actual name. The patch returns the replacement file;
it does not modify the checkout. The example selects 2.0.0 rather
than the younger 3.0.0. A subsequent plan with the returned file has
no further ready edit at the original clock.

The admitted shape is one ordinary single-quoted declaration, either
the root Gemfile with its explicit source or the root runtime gemspec
block above. The cold compact index must identify one package and agree
exactly with all the dated V1 version rows. The gem response is the
empty object. Unique, stable numeric triples keep ordinary ordering
consistent across the two forms. The compact header is not the
publication date; each V1 day counts from midnight UTC. A second
declaration, a partial list or a missing date is outside this scope.
This does not implement Ruby version ordering for arbitrary ranges,
a live service, or native reporting of the source's pending entries.

## Native comparison

```sh
python3 -B scripts/rubygems_literal_native.py \
  --binary "$RENOVO" --legacy-binary "$PREVIOUS_RENOVO" \
  --reference-root "$RENOVATE"
```

Comparison window: 2027-01-02T05:00:52Z to 2027-01-02T05:01:02Z.
All 32 supplied commands matched: 12 initial choices, eight exact edits
and 12 fresh decisions. Four fresh source observations still had a
pending 3.0.0. The comparison only checks that there is no further
ready native edit in those cases, not pending text.

The previous binary and candidate produced identical stdout for
34 pairs of legacy label commands and 2 pairs of inventory commands.
New requests differ from legacy labels in four initial decisions:
for each manager, `before` offers no edit and `earlier` selects 2.0.0
instead of 3.0.0. This matches the implicit thirty-minute buffer.
Both explicit zero-buffer controls still select 3.0.0.

The same builds matched 199 additional pairs across the adjacent
supplied, label-only and inventory paths: 69 Galaxy role, 62 Maven
literal and 68 Packagist P2 command pairs.

The run started at 2027-01-02T04:54:58Z on official Rust 1.101.0
with mold and one build job. Formatting, 144 tests in 26 selected suites
(`cargo test`, none ignored or filtered), strict all-target/all-feature
Clippy and the offline debug build passed. The archived candidate
was restored and compared byte for byte to the compiled executable.
The earlier executable was independently restored and verified.

The comparison baseline is a clean release build of `dfe853be`,
with the same production tree as the source-only parent. The artifact
paths changed during recovery. The previous run's binaries and logs
were not used or counted.

- Candidate `310698bd26c1feec0cdff6de173281913a0a6c155c727f00881bad364f2144f3`,
  source tree `c45aa39d8cbe178353427c5d897a0cfcf2a06312e64fbef85c4827567120b960`,
  binary SHA-256 `2e0bcf038dc0ac78ff628487ab3427fa2391d018f75474c30749960a583d1f5c`,
  gzip SHA-256 `8611b824dbe2fe2b26ba1034d7dd76cfbca19f62abc5be5f5326839480fd186b`.
- Parent `6355b6e21ac991ba8ef3693634b2ee5e1601112fb944a55ede432df0aa11aa69`,
  source tree `a745e78a7a6cc27f729cc25e94ded55e4714903b5d598bf4b8c643b20f641942`,
  baseline binary SHA-256 `60ac072f0b217babe035021d09309e2dc5411e32cb188e4798c39ed5fa80c443`,
  gzip SHA-256 `33aea6d4532deb6343c4cdb17dfbdb9793dc417552b334ce0e7810afaa69ea1b`.
- Cargo test log SHA-256 `5881030d001db067b3203c133148d9bd7589a90993ffea4f52818881cd641eb3`.
- Clippy log SHA-256 `59ef6be760966d9ad623b8805777c574dc6f268ef8ea993be68f471a7148d69a`.
- Native comparison SHA-256 `0f0558fc9a266efeb9b50373740c59f6f4247aa40bdc7d10f2d5d3af343ff254`.
