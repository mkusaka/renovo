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
