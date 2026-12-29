# Offline CLI benchmark

On Linux, build the optimized binary, then run from the repository root:

```sh
python3 scripts/benchmark.py fixtures/mixed.json --binary target/release/renovo --runs 20
```

Each invocation starts a fresh `renovo plan` process against identical input bytes.
The first observation is separate from the repeated samples. No filesystem cache
flush occurs, so the first run is not guaranteed cold. A failed command, invalid
report or byte difference across runs fails the benchmark.

Wall time includes launch, input and report I/O, and exit. Parsing the output and
checking its digest occur outside the timer. Linux `wait4` supplies per-child CPU
time and maximum resident set size in KiB. This high-water mark may include
pre-exec launch overhead. It is not heap usage, cgroup-wide memory, or GiB-seconds.
The benchmark covers the offline planner only, excluding registry access, package
manager execution, isolation, and publication.

Keep the same hardware, build profile, fixture hash, and OS for comparisons. Record
the revision and toolchain with each result. No upstream performance baseline has
been established.

## Debug smoke run

An unoptimized build on the mixed npm and Bundler fixture produced identical
output across 11 invocations. The initial invocation took 72.10 ms. The ten
repeats had median wall time 320.53 ms (range 63.95–982.23 ms) and a maximum
reported child RSS of 13,824 KiB. This run overlapped other builds. The spread
and launcher overhead make it unsuitable as a performance target or comparison
against Renovate. These numbers only check that collection works.

- Snapshot SHA-256: `425a310b0cc3e5d9c941d63aea719250d6bb373cd6d65d6fe8c7f7a46ebab078`
- Report SHA-256: `f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`

## Release profile smoke run

A local Linux ohm-rust release build with mold produced the same plan across
11 fresh invocations for the 60-manager fixture at snapshot SHA-256
`45df9a8660174cf19e8f65cdf95a482702d4955fb2e63bbc03c51126b9a17f14`.
The first invocation took 114.89 ms. Median repeat wall time was 95.19 ms.
Peak child RSS among repeats was 13,696 KiB. The fixture evolves, so compare
its digest before using this run as a baseline. Concurrent builds and launcher
overhead limit interpretation.

The same binary completed the pinned grouping shadow case with zero differences
and no warnings. The five repeats had a median of 25.65 ms. Maximum observed
child RSS including startup was 17,536 KiB. The generous smoke limits were
2,000 ms and 65,536 KiB. For the separate in-process comparison with the real
upstream modules see [the paired grouping experiment](group-benchmark.md).

## Reducing memory during reporting

`python3 -B scripts/scale.py BEFORE AFTER --count 4096 --runs 5` builds a
synthetic cross-directory group and checks that both executables emit the
same bytes. On the 60-manager release build the original reporting path
cloned update strings into owned jobs and built a second JSON tree. The
comparison build borrowed immutable updates, freed the discovery and
release arrays before reporting, serialized typed fields and buffered stdout.
Both used ohm-rust and mold. The report hash was
`7067221e5f77b8915d4277c70f47e48080f5c1af379a3f4a2281e137f4f389e7`.

The maximum child RSS among five repeated processes fell from 29,172 to
23,136 KiB in this run. The launcher, concurrent builds and filesystem caches
affect the measurements. This experiment does not measure package tools,
repository checkout or the total service footprint.

## Scale gate

`python3 -B scripts/scale_gate.py` runs the release binary with 4,096
independent package files. It checks the exact partition set, one group,
the requested target version, no diagnostics and identical bytes across
five invocations. The first four invocations measure memory and timing.
CI rejects a peak above 65,536 KiB or a median above five seconds for the
three warm runs. These ceilings are regression checks on a synthetic
workload. They exclude registry, supervisor and package tool costs.
A debug run of the public-plan snapshot measured 23,268 KiB peak child RSS
and 762 ms median wall time. Release results depend on host contention.
