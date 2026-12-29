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
