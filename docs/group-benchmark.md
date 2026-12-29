# In-process grouping benchmark

This Linux benchmark runs the [grouping snapshot](../fixtures/oracle/groups.snapshot.json)
through Renovo and the pinned Renovate modules. Five direct npm dependencies
receive one synthetic minor release each. Three ordered package rules assign
two named groups and disable one dependency. The harness requires all four
updates, both groups and the diagnostics to match the [upstream reference](../fixtures/oracle/groups.reference.json)
on every iteration.

## Running

Prepare the isolated upstream tree using the npm grouping instructions in
[oracle.md](oracle.md). Keep the same shell with `work` pointing to that
tree. Build the example again after changing the snapshot, which it embeds.
For an optimized run using the local ohm-rust toolchain and mold:

```sh
RUSTFLAGS="-C link-arg=-fuse-ld=mold" cargo build --locked --release --example group_benchmark
python3 -B scripts/group_benchmark.py "$work" --runs 20 > samples.json
```

The script expects Linux procfs, Python 3.12+ and Node.js 24. Upstream source
verification and all setup downloads occur before measurement. It launches
the Rust example, waits for its exit after all requests, then runs Node with
the permission model enabled. No registry or platform traffic is required.

## Reading results

- `startup` measures process launch until a ready signal. Node imports the
  pinned TypeScript modules during this interval. Lazy initialization can
  spill into the first request. No filesystem caches are flushed.
- `first` measures the initial request in the running worker. `repeated`
  contains later requests to that same worker. Each request includes pipe
  overhead, snapshot parsing, extraction, rule evaluation, grouping and
  compact JSON output. Validation and memory sampling occur outside the
  timer. Wall times use a monotonic clock and are reported in nanoseconds.
- `rss_kib` and `peak_rss_kib` read Linux VmRSS and VmHWM in KiB from the
  child process immediately after each response. VmHWM is cumulative over
  the worker's lifetime. RSS is approximate and includes shared code pages.
  These figures exclude the driver, package manager jobs and credential
  proxy. They cannot establish a per-repository memory budget.

The work differs between implementations. Renovate executes its npm extractor,
normalizes dependency names and generates branch metadata from injected
updates. Renovo selects releases and plans groups without generating branch
metadata. Neither worker applies patches or publishes changes. This experiment
does not measure either complete CLI, production throughput, or the effect
of changing implementation language alone. Compare distributions on the
same quiet runner across multiple launches before setting performance gates.

## Shared-runner smoke result

One process per implementation served 21 matching requests, including 20
repeated measurements each. The Rust example was a debug build using
ohm-rust 1.100.0-dev with mold. The reference ran on Node.js 24.24.0 at
Renovate revision `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
The snapshot SHA-256 was `423288f635640b4ff99387c7b8bd9f78d743fea4a3ff040aff0a7b1c5bf05e5b`.

| Metric | Renovo example | Renovate modules |
| --- | ---: | ---: |
| Launch to ready (ms) | 75.59 | 65,908.61 |
| First request (ms) | 49.40 | 3,312.41 |
| Repeated median (ms) | 83.82 | 689.76 |
| Repeated range (ms) | 4.30–1,437.46 | 66.57–2,951.32 |
| RSS at ready (KiB) | 2,692 | 383,236 |
| RSS after first request (KiB) | 6,308 | 385,028 |
| RSS after last request (KiB) | 6,360 | 430,388 |
| Peak RSS through last request (KiB) | 6,360 | 435,116 |

Concurrent builds created substantial timing variation. Treat these figures
as evidence that measurement and comparison work. They are unsuitable for
speedup estimates or production sizing. The Node worker's memory was still
changing during the run. Longer runs and process-level replication are
needed to distinguish cache growth from transient allocations.

## Paired CI check

The reference workflow builds the example in release mode and passes it as
the second argument to the verification script. Both workers must match the
pinned projections on 21 requests. The 65,536 KiB ceiling applies to Renovo's
highest sampled VmHWM, including startup. The compact report also records
the Node worker's peak and both median processing times. Timing and the
relative memory ratio remain informational because runner load varies.
Omitting the second argument preserves standalone oracle replay.

The [first optimized comparison](https://github.com/mkusaka/renovo/actions/runs/52507252832/job/162443794284)
completed 21 matching requests per worker on one hosted runner. Renovo
recorded 5,340 KiB peak RSS and 0.116 ms repeated median. The reference
modules recorded 464,856 KiB and 18.76 ms. The Renovo worker met its
65,536 KiB ceiling. These figures describe only the paired grouping sample
and exclude the CLI, registry, sandbox and publisher.

### Larger synthetic group

The reference driver repeats the comparison with `--dense --runs 4`.
The harness expands the reviewed five declarations into 128 names in
each group and one disabled declaration. It constructs the expected
partition from the original reference, then independently checks both
workers against it on every request. The Rust example receives this
synthetic snapshot in a private benchmark environment variable. The
Node worker embeds the same serialized input. Never substitute private
data into this benchmark. The original small benchmark uses the compiled
fixture when the variable is absent.

On the local shared Linux runner, one unoptimized Ohm Rust build using
the planner from the request-time broker change peaked at 9,352 KiB.
The pinned Node 24.24.0 Renovate grouping process peaked at 710,972 KiB.
Median wall time across the four repeats was 8.9 ms and 3,670.701 ms,
respectively. The run overlapped compilation and different processes
experienced different contention. The comparison includes module loads
and the upstream grouping machinery. It excludes package installation,
SCM operations and total service memory. Do not extrapolate these values
to a production speed ratio. CI enforces the existing 65,536 KiB Renovo
ceiling on both cases.
