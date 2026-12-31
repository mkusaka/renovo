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

Run `python3 -B scripts/scale_gate.py` against the release binary on Linux.
The first two fixtures each produce one group of 4,096 exact npm updates. The first
fixture places the same dependency in 4,096 directories. The second puts
4,096 distinct dependencies in one package.json. The gate verifies job
partitioning, dependency membership, targets, no diagnostics and identical
report bytes across five invocations per fixture. It measures peak child
RSS across the first four processes and median wall time across processes
two through four. The fifth process checks the report content. Each fixture
must stay at or below **65,536 KiB** and **5,000 ms** independently.

A local unoptimized build during concurrent compilation produced these
diagnostic measurements with the same gate.

| Layout | Jobs | Peak child RSS (KiB) | Median wall time (ms) |
| --- | ---: | ---: | ---: |
| Separate directories | 4,096 | 23,192 | 651.164 |
| Single manifest | 1 | 24,704 | 672.908 |

### Workspace ownership and memory

The same gate runs the release planner on a third snapshot with 3,072
updates in a single cross-ecosystem group. Each of three owners contributes
1,024 member manifests. The npm root uses distinct literal selectors, pnpm
uses a single glob at a virtual root and Cargo reaches a chain of path
dependencies from one explicit member. All Cargo packages inherit a default
version. The input contains 3,075 files and 3,153,924 potential selector
and manifest pairs. The snapshot SHA-256 is
`4cfbaed0486668a1e44ded5c3a87742cad35f0d3e5c4ea9562e5411111247da3`.

The audit checks each owner's ordered membership, affected paths and lock
blockers, plus every checked file and isolated job's dependency and target.
All five outputs must have identical hashes. Each stdout pipe is capped at
8 MiB and each invocation has a 60-second deadline. The default limits
are 65,536 KiB maximum child RSS across all five invocations and 5,000 ms
median wall time for the three repeats between first run and audit. These
are acceptance thresholds. A passing fixture validator alone provides no
production memory or latency measurement. CI records both digests and
the measured values in the workspace row of the scale gate.

### Internal npm ownership profiles

Run `python3 -B scripts/workspace_scale.py --binary target/release/renovo`
on Linux for separate end-to-end measurements. Pass `--profile wide` to
select one layout. Each row reports a snapshot and report digest, median
CPU and wall time for five repeats after a cold run, and peak child RSS
across those six invocations plus an independent structural audit.
The harness checks every output digest and caps each report at 8 MiB.
Linux child high-water readings can include a launcher's resident memory
floor. Compare runs under the same supervisor and toolchain.

| Profile | Shape | Expected result |
| --- | --- | --- |
| `mixed-internal` | Existing three-owner fixture plus a ring of 1,024 internal npm references | 4,096 extracted dependencies, the same 3,072 jobs |
| `sparse` | 8,192 independent manifests with one dependency each | No workspace or update |
| `wide` | 8,192 named members with only 32 internal links | One owner, no lookup warning |
| `unnamed` | 8,192 unnamed members using folder identities | External release records supplied |
| `external` | 8,192 named members sharing one external package | No pending update |
| `dense` | 64 members, each with 64 internal and 64 external entries | 8,192 declarations and no pending update |

No internal release metadata is supplied. A missed internal link therefore
produces a lookup warning and fails the profile. The existing scale gate
continues to use its original input and thresholds.

An isolated unoptimized Ohm experiment compared the discovery and internal
lookup code in one executable. Each variant received identical predecoded
files and extracted dependencies. Five timed pairs followed one warm-up,
alternating execution order. The thread runtime came from Linux
`/proc/thread-self/schedstat`. Five fresh processes per variant separately
reported their own `VmHWM`. This excludes provider extraction, version
selection and serialization from the CPU window.

For `wide`, the original secondary index visited the root and all 8,192
members. Probing the already sorted member list for 32 requested paths
needed only 32 entries. Median thread CPU decreased from 442.60 to
285.75 ms and all five paired observations favored the smaller index.
Median process high-water RSS was 8,164 and 8,100 KiB respectively.
This small RSS difference is inconclusive. The concurrent host showed
substantial timing variation even on independent inputs.

The [filter](../src/planner/internal.rs) uses this path when one named
owner remains and dependency count is at most one quarter of its member
count. Tests cross that threshold with 15, 16 and 17 members for four
requests. For a single owner with more requests, the planner can omit the
secondary index entirely when no npm dependency names an explicit member
and the root and members contain no npm alias markers. Both checks matter.
An external registry target may use a local member's name as an alias.
Mixed ecosystems retain the original lookup path. All-inferred owners and
plans without internal matches avoid unnecessary bookkeeping.

A follow-up with the unchanged manifest inventory and original alias
scanner measured the `external` case over nine alternating timed pairs.
The secondary index fell from 8,193 entries to zero. Median thread CPU
fell from 457.57 to 240.75 ms, but only five individual pairs improved.
Five fresh-process readings per variant gave median high-water RSS of
10,916 and 10,812 KiB. These noisy results support checking the same
profile in an optimized build before drawing any throughput conclusions.

Two broader experiments were discarded. Reusing the path map for every
profile gave inconsistent results on dense and external-only layouts.
Splitting the manifest inventory by ecosystem and building it only when
declarations were present cut the nominal path storage in half on mixed
inputs. However, independent snapshots repeatedly took more CPU time
and the mixed workload also regressed. The original global admission
budget of four million candidate comparisons remains in force. A boundary
test supplies 4,000 npm patterns and 1,000 interleaved Cargo and npm
manifests, then adds one more Cargo manifest to check rejection.

### Single-manifest validation

Previously each update required a fresh manifest scan and a copy of the
intermediate text. During `plan`, a file with at least two plain, stable
three-component npm pins now uses one native location pass. An index of
requested package names rejects duplicate requests. Every target must
match one complete dependency identity, have a disjoint literal span,
and change its value. Replacing only the digits and dots cannot change
JSON structure or another package's position relative to the other tokens.
The checker retains the file's hits and request index while validating
that file. It discards them before processing the next file.

The sequential editor still checks ranges, mixed edits, Bun, single edits
and custom managers. Candidate direction is a planner policy decision.
Patch construction and publication always reconstruct all edits, including
aliases, and publication still compares the entire proposed file map.
A successful dry run grants no write permission.

A separate diagnostic compared two adjacent unoptimized Ohm builds linked
with mold. For each size, call `benchmark(binary, dense_fixture(count), 2)`
using the functions in `scripts/benchmark.py` and `scripts/scale_gate.py`.
The table reports median child CPU time for the two repetitions after
startup and the highest child RSS of those repetitions. Report hashes
matched across builds for each paired size.

| Exact pins | Before CPU (ms) | After CPU (ms) | Before RSS (KiB) | After RSS (KiB) |
| ---: | ---: | ---: | ---: | ---: |
| 128 | 805.4 | 19.2 | 15,152 | 14,796 |
| 256 | 1,488.4 | 42.9 | 15,464 | 15,204 |
| 512 | 8,416.4 | 35.3 | 15,632 | 15,280 |

An earlier 4,096-pin input with the same shape exceeded the old build's
60-second wall deadline. The new dense fixture recorded 399.1 ms median
child CPU and 19,632 KiB peak repeated child RSS. No paired 4,096-pin
speedup or byte-equivalence claim follows from that timeout. The builds
also include changes outside the validation routine. Small sample sizes,
concurrent compilation and launcher memory affect these measurements.
Use the optimized CI gate for regression tracking. Both experiments
exclude registry calls, supervisor memory, package tools and publication.

## Offline SCM page decoding

Run `python3 -B scripts/scm_benchmark.py BEFORE AFTER --runs 5` on Linux
with two locally built CLI binaries. The script feeds 1,000 synthetic open
GitHub PRs with 10 KiB bodies to `renovo scm`. Only one row is tracked.
It alternates binary order after one warmup per binary, checks the exact
decision and requires byte-identical output. The 50-row layout models
regular API pages. The single 1,000-row page is a stress case for the
offline reader.

Local debug builds used ohm-rust 1.100.0-dev (ohm-1.100.0-18) with mold.
The earlier parser buffered a complete page for untagged enum matching.
The later parser dispatched directly on the first JSON token. The table
shows medians over five measured invocations per build and layout.

| Rows per page | Decoder | Child peak RSS (KiB) | CPU (ms) | Wall (ms) |
| ---: | --- | ---: | ---: | ---: |
| 50 | Buffered | 31,976 | 367 | 778 |
| 50 | Direct | 31,928 | 489 | 938 |
| 1,000 | Buffered | 33,456 | 402 | 987 |
| 1,000 | Direct | 31,996 | 361 | 780 |

The smaller pages showed little RSS difference. The single large page
used 1,460 KiB less median peak RSS with direct decoding. Builds and tests
ran concurrently and timings varied in both directions. These samples
cannot establish a general speed improvement. Linux child high-water
marks can include launcher costs. The experiment does not measure the
separate live GitHub typed reader or registry requests.

For reproducibility, the SHA-256 digests below identify the concatenated
source bytes of `src/scm.rs`, `src/scm/github.rs`, `src/scm/review.rs` and
`src/scm/vendor.rs`, in that order, at the time of measurement.

- Buffered source digest `c1d2b05c218ae5396ce5a99ed569d4ad0d70ae56b4298cb1c29e802b342d8db0`
- Direct source digest `3e466663b38d075e9965faa856c62e3de2087c917fb0f1fac05f1dfdfb3ab8ba`
- Decision digest `fb1a2e7d01d39e93839fa76061af505b69ffc29f81a7a13bdaa0d589ea1b65a1`

## Repeated SemVer histories

A single plan can reference the same dependency from many directories. For
stable SemVer pins with at least 32 release labels, the planner retains
references to at most three winning labels per lookup and current major/minor
pair. The cache holds up to 64 such pairs and expires at the end of the call.
Each file still applies its own grouping, enablement, minimum size and
precedence checks. Docker, Go modules, OCB, loose versions, prerelease pins,
active release-age checks, version filters, multiple series and policies
that permit unstable releases retain the ordinary release scan.

The comparison below used local Linux ohm-rust debug binaries with mold
before and after this change. Each case used a single npm dependency and
a different package file per directory. Each executable had one initial
invocation and five repeats. Values show baseline followed by optimized.
The first two cases ran the baseline first. The final case reversed the
execution order. All paired reports matched byte for byte.

| Directories | Releases | Median wall (ms) | Median child CPU (ms) | Peak child RSS (KiB) |
| ---: | ---: | ---: | ---: | ---: |
| 512 | 1 | 620 → 821 | 417 → 322 | 14,848 → 14,848 |
| 512 | 512 | 1,894 → 1,163 | 1,106 → 543 | 14,720 → 14,744 |
| 128 | 2,048 | 734 → 134 | 382 → 96 | 13,824 → 13,824 |

Concurrent builds and contention substantially affected timing. The
one-release control bypassed the cache and had higher median elapsed time.
Only the two longer histories showed lower elapsed and CPU time together.
These are local smoke measurements. They establish neither a production
speedup nor a reduction in memory usage.

```sh
python3 -B scripts/scale.py BEFORE AFTER --count 512 --releases 1 --runs 5
python3 -B scripts/scale.py BEFORE AFTER --count 512 --releases 512 --runs 5
python3 -B scripts/scale.py AFTER BEFORE --count 128 --releases 2048 --runs 5
```

The 512-release report SHA-256 was
`38690aa7a8f88b5f43f373c0543b706d467e155f3ffbc92f471c192473a61f36`.

### Releasing display text while decoding

A second paired run used the same workload, debug toolchain and five-run
procedure. The new decoder validates titles, subjects, descriptions and
bodies, then drops each field before retaining the row. The complete input
bytes still live until parsing finishes. The candidate build also included
additional checks on vendor metadata, so this comparison measures the two
builds together. All output bytes matched the decision digest above.

| Rows per page | Display text | Median child peak RSS (KiB) | Median CPU (ms) | Median wall (ms) |
| ---: | --- | ---: | ---: | ---: |
| 50 | Retained | 32,052 | 366 | 807 |
| 50 | Released | 22,156 | 384 | 800 |
| 1,000 | Retained | 32,032 | 645 | 823 |
| 1,000 | Released | 22,284 | 532 | 1,125 |

Median peak RSS decreased by 9,896 KiB and 9,748 KiB respectively.
The workload includes about 10 MiB of unused display text. Smaller bodies
will leave less memory to recover. Concurrent compilation and tests limit
timing comparisons. The retained source used the direct decoder above.
The released source digest under the same convention was
`29872705a60442655a19024bfef7ffdfd3ef53e4077253723f60479b601ed57b`.

## Deterministic dispatch budget checks

The [mixed artifact test](../tests/artifact.rs) queues one npm, one Cargo
and one Bundler job. Each requests 512 MiB and has a 90-second timeout.
Three worker slots are available under a 1,024 MiB reservation budget.
The first two jobs consume both 512 MiB permits. Admission of the last job
stalls once, because a worker slot is open but the remaining budget is zero.
The supervisor releases a permit when it receives the corresponding result.
Either completion order therefore leads to the same expected counters.

| Counter | Expected for a successful batch |
| --- | ---: |
| Initial jobs | 3 |
| Initial weight (MiB) | 1,536 |
| Peak outstanding jobs | 2 |
| Peak reserved (MiB) | 1,024 |
| Budget stalls | 1 |
| Accepted outputs | 3 |
| Pending jobs | 0 |
| Pending weight (MiB) | 0 |
| Reserved at exit (MiB) | 0 |

Provision the [offline manager images](sandbox.md#offline-cargo-and-bundler-image-probes)
and the npm image as in CI. Run the test on the target rootless Podman host.

```sh
cargo test --locked --test artifact real_mixed_batch_stays_within_two_worker_reservations -- --ignored --test-threads=1
```

The test runs the batch twice. The library invocation checks each lock and
all counters. The separate `artifact-stats` invocation must emit exactly the
versioned aggregate report on stdout and leave stderr empty. The table
gives expected scheduling invariants. It provides no measurements of RSS,
CPU time, throughput or peak physical overlap. For a performance comparison
collect cgroup and supervisor metrics separately on the same provisioned
host with the same images, workload and toolchain.

## Matched public controls across two builds

The [public benchmark](../scripts/public_performance.py) checks the staged
input hashes against [the reviewed inventory](../fixtures/public-corpus.json).
It runs extraction once outside the timer and derives synthetic releases
from that executable's extracted dependencies. It excludes the project's
Renovate config and applies the same control config for all projects.
The timed invocations use exactly the serialized snapshot whose SHA-256 and
byte length are reported. The binary and complete plan output also have
independent SHA-256 fields. A changed plan between samples rejects the run.
Keep both builds in stable locations during the benchmark. Before reporting
a project's measurements, the driver rechecks each executable's file
identity, size, and timestamps against those observed when it hashed the
file. A detected change discards that project's measurements and fails
the command. The checks observe the paths at those points in time.

For this observation the local Linux x86_64 host used an AMD EPYC 9V74 and
ohm-rust 1.100.0-dev (0b3807717, ohm-1.100.0-18) with mold. The builds
differ in source revision **and** optimization profile. Their identifiers
are local build numbers and exact executable digests.

| Build | Executable SHA-256 |
| --- | --- |
| Debug 54 | `06811a2e1d4890891ac77d2e2df39511e7601458e3a36c40881bbed717043ad0` |
| Release 47, remapped preview | `2a9ff07cb870bc7f28827a5b7a12a75974ed329ba61633b8a773598c518fb851` |

Only five of nine inputs had identical prepared bytes and identical output
bytes. The three Go inputs and the Ruby input had different release catalogs
after extraction changed. They are excluded from this table. Each entry used
one first process and ten additional fresh processes, alternating which
build ran first between projects. Wall time is the median of the ten repeated
runs. RSS is the largest kernel-reported child peak across all eleven runs.
The digest columns show the first twelve hexadecimal characters.

| Project | Bytes | Input SHA-256 | Plan SHA-256 | Debug ms | Release ms | Debug / release peak KiB |
| --- | ---: | --- | --- | ---: | ---: | ---: |
| eslint-plugin-with-tsc-error | 67,983 | `b1591319485a` | `f8d1305ac756` | 68.388 | 15.394 | 15,104 / 15,104 |
| lunox | 3,827 | `9c998395a2b0` | `e92373f40d36` | 142.459 | 21.817 | 15,104 / 15,104 |
| mcp-shell-server | 148,781 | `b00de2f80437` | `13615d3f597e` | 124.697 | 59.850 | 15,360 / 15,360 |
| pi-speed-mode | 70,968 | `6dedc8bbbd80` | `0e7c5e31f265` | 52.677 | 12.281 | 15,360 / 15,360 |
| remelt | 673 | `4023db6b998d` | `e47cee05f354` | 18.165 | 8.869 | 15,360 / 15,360 |

The separate no-op child control (`/bin/true`) measured 14,976 KiB for
the first debug row. For all other observations it equaled the corresponding
reported planner peak. In a separate check, holding another 12 MiB in the
Python parent changed the no-op child peak from 14,464 to 26,880 KiB and the
remelt release child peak from 14,592 to 26,880 KiB. This host's launch
footprint masks small planner RSS differences. Subtracting two peak values
would give a misleading memory estimate. The raw peak remains the budget
gate. A process-specific [accounting test](../scripts/test_public_performance.py)
checks each child PID and its actual `wait4` peak against the report.

These observations do not establish a speedup or a memory improvement.
The machine was shared with other work, and timing includes process startup.
To reproduce the controls with separately retained local builds, use two
trusted executables on the same Linux host.

```sh
python3 -B scripts/public_performance.py "$SNAPSHOTS" \
  --binary "$CANDIDATE" --baseline "$BASELINE" --runs 10 \
  --max-rss-kib 65536 --max-median-ms 2000 --max-rss-growth-percent 10 --max-median-growth-percent 15
```

The paired run alternates which executable starts first between projects.
It requires equal prepared byte counts, repeated run counts and both full
SHA-256 digests for the snapshot and plan. An unmatched project fails the
command and emits no comparative measurements for that project. The
historical two-build example above would therefore fail on four projects.
The candidate's absolute limits always apply. The optional growth setting
also requires a positive baseline peak and compares raw peaks per project.
For example, 10 allows up to 110% of the baseline RSS. Choose this limit
from repeated observations on your deployment hardware. Omit
`--baseline` and both growth options for the single-build CI check.
The optional median gate compares unrounded wall times per project. A
15 percent allowance here is an example for paired runs on an idle host.
It is independent of the absolute latency and RSS limits. A nonpositive
baseline fails the corresponding relative check.

On Linux, add `--observe-overlap` to replay two copies of each paired
public snapshot in four planners. An odd final snapshot runs four copies
of itself. Each report must match its serial digest. The last row in
each pair includes the snapshot digests, complete sweep count, sampled
peak RSS sum, and sampled peak PSS sum. The sampler reads
`/proc/PID/smaps_rollup` and requires a complete sweep while all four
planners are running. A workload that finishes too quickly may fail
with no overlap result. These sampled totals are a separate observation
from the sum-of-peaks gate enabled by `--max-total-kib` and may miss
short peaks between sweeps.

### Matched public controls with a frozen catalog

Use `--frozen-catalog` when you want to time planning on the same input
even if extraction differs between builds. The driver checks the public
manifest hashes, applies the reviewed releases, and checks the SHA-256 of
the complete serialized snapshot. Both timed builds and the optional
concurrent replay use those same bytes. The plan reports still have to
match byte-for-byte in a paired run.

To draft a catalog for all nine staged projects, use a separately chosen
trusted build to extract the dependencies once. This uses synthetic
release probes and makes no registry requests. Review the catalogs and
keep the exact draft as the approved input if it fits the comparison.

```sh
PYTHONPATH=scripts python3 -B - "$SNAPSHOTS" "$REVIEWED_BUILD" "$DRAFT_CATALOG" <<'PY'
import hashlib
import json
from pathlib import Path
import sys

from public_corpus import read_files
from public_performance import executable, prepare, verify_executable

root, build, output = map(Path, sys.argv[1:])
inventory = json.loads(Path("fixtures/public-corpus.json").read_bytes())
binary, _, version = executable(build)
projects = {}
for name, case in inventory.items():
    data = prepare(binary, read_files(root / name, case["files"]))
    projects[name] = {
        "snapshot_sha256": hashlib.sha256(data).hexdigest(),
        "releases": json.loads(data)["releases"],
    }
verify_executable(binary, version)
with output.open("x") as stream:
    json.dump({"schema": 1, "projects": projects}, stream, indent=2, sort_keys=True)
    stream.write("\n")
PY

python3 -B scripts/public_performance.py "$SNAPSHOTS" \
  --binary "$CANDIDATE" --baseline "$BASELINE" --frozen-catalog "$APPROVED_CATALOG" \
  --runs 10 --max-rss-kib 65536 --max-median-ms 2000
```

Prepare and review a new commitment if the release map changes. A fixed
catalog makes the planner inputs equal, but an observed plan difference
still fails the comparison for that project.

## Packaged Linux planning

The [candidate run](https://github.com/mkusaka/renovo/actions/runs/52530782084)
at revision `54d380b` passed the 21 behavior hashes and the synthetic
4,096-job grouping gate on both native runner types.

| CPU | Peak child RSS in KiB | Repeated median in ms |
| --- | ---: | ---: |
| x86_64 | 27,800 | 24.549 |
| aarch64 | 26,408 | 26.049 |

This checks planning in a fresh process. It excludes package manager
processes, registry latency and sandbox setup. The runners differ and the
two wall times do not establish a relative CPU performance result.

[Revision 20fca13](https://github.com/mkusaka/renovo/actions/runs/52535514137)
repeated the 4,096-job check. The x86_64 build measured 27,684 KiB and
19.955 ms, the aarch64 build 26,436 KiB and 18.454 ms. Both jobs compared
an independent offline rebuild with the original executable, compressed
archive and checksum file byte for byte. Each job passed 511 Nextest cases
with 20 environment-dependent exclusions. These are individual runs on
shared infrastructure.

### Native preview controls at revision `4e16bf0f`

The [x86_64 job](https://github.com/mkusaka/renovo/actions/runs/52546679276/job/162578104933)
and [aarch64 job](https://github.com/mkusaka/renovo/actions/runs/52546679276/job/162578105539)
each ran the packaged executable on Ubuntu 24.04. The table reports median
wall time over three repetitions after the first invocation. Peak child
RSS includes that first invocation. Each invocation starts a fresh process.

| Synthetic workload | x86_64 ms | x86_64 KiB | aarch64 ms | aarch64 KiB |
| --- | ---: | ---: | ---: | ---: |
| Plan 4,096 jobs | 28.465 | 27,752 | 25.826 | 26,432 |
| Plan 192 npm manifests | 167.33 | 22,120 | 155.04 | 21,088 |
| Reject invalid `plan-public` input | 41.72 | 22,136 | 45.98 | 21,080 |
| Reject invalid `branch-locked` input | 42.23 | 22,136 | 43.17 | 21,080 |

Both plans passed the 65,536 KiB and 5,000 ms limits. The 192-manifest
input contained 12,601,541 bytes and produced the same report digest
on both architectures. The two refusal controls passed the 32,768 KiB
and 2,000 ms limits. They check a specific diagnostic, exit code 1 and
empty stdout before any registry access or branch creation.

Each runner verified a byte-identical offline rebuild of its own binary.
The manifest and refusal controls also measured that rebuild separately.
The table excludes those repeat builds. These measurements cover the
CLI only. They cannot establish relative CPU speed, worker memory usage
or live registry performance.

### Native preview controls at revision `42039253`

The [x86_64 job](https://github.com/mkusaka/renovo/actions/runs/52693647787/job/163076142487)
and [aarch64 job](https://github.com/mkusaka/renovo/actions/runs/52693647787/job/163076142965)
passed on Ubuntu 24.04. Each cell below describes the packaged CLI.
The wall times are medians of three repetitions after an initial process.
The peak RSS includes that first process.

| Synthetic workload | x86_64 ms | x86_64 KiB | aarch64 ms | aarch64 KiB |
| --- | ---: | ---: | ---: | ---: |
| Plan 4,096 updates in 4,096 jobs | 25.587 | 28,316 | 25.137 | 26,892 |
| Plan 4,096 updates in one job | 18.536 | 30,216 | 18.621 | 28,792 |
| Plan 192 npm manifests | 141.59 | 22,260 | 154.65 | 21,008 |
| Reject invalid `plan-public` input | 34.68 | 22,244 | 46.72 | 21,016 |
| Reject invalid `branch-locked` input | 34.64 | 22,244 | 43.60 | 21,016 |

Relative to `4e16bf0f`, the 4,096-job peak rose by 564 KiB on x86_64 and
460 KiB on aarch64. Those jobs ran on separate hosted machines and did
not record matching full plan digests across revisions. A controlled
rerun on the same host is needed to attribute the difference. The
192-manifest test did record the same full plan digest across revisions
and architectures. Its peak rose by 140 KiB on x86_64 and fell by 80 KiB
on aarch64.

Both architectures produced matching snapshot and staged-review digests
for each Git object format in the 256-file control. This control records
elapsed time only. The table does not measure Git subprocess memory,
concurrent isolated workers or production traffic.

## Object validation and worker memory

The [Linux CI test](https://github.com/mkusaka/renovo/actions/runs/52540786328/job/162557745489)
at revision `93f0cf9` ran mixed npm, Bundler and Cargo jobs with separate
512 MiB limits. The sorted cgroup peaks were 10,981,376, 21,487,616 and
36,962,304 bytes. The scheduler admitted two jobs at a time, counted one
stall and returned the outstanding reservation balance to zero. The
reported values do not identify which manager used which peak or establish
a simultaneous service-wide maximum. Both architecture builds passed
575 tests and the same 192-manifest control. The x86_64 planning peak was
22,292 KiB and the arm64 peak was 21,072 KiB on that control.

Before retaining offsets for exact edits, JSON providers used to allocate
a complete tree and drop it. The new visitor consumes the same serde_json
tokens without retaining the tree. This preserves string, number and depth
validation even on unused fields. The microbenchmark isolates this step.

```sh
cargo build --release --locked --example json_scan
for mode in value scan scan value; do
  python3 -c 'import json; print(json.dumps(dict(description="x"*(12<<20),dependencies={"widget":"1.0.0"})))' |
    target/release/examples/json_scan "$mode"
done
```

On the local optimized Ohm build the 12,582,969-byte input peaked at
25,736 and 25,744 KiB in tree mode, compared with 13,516 and 13,512 KiB
in visitor mode. Each invocation measures its own Linux high-water mark
and reports the median of seven validation times. The local run used a
regular file for stdin. The large description is deliberately synthetic.
A normal project with small manifests may see little change.

### Decoding the outer request

Run `python3 -B scripts/envelope_memory.py --before OLD --after NEW --runs 3`
on Linux. The benchmark constructs a synthetic 192-manifest snapshot in a
separate process. The public request includes an incompatible release
table and the first locked request lacks a base revision. Both must exit with
their exact rejection, empty stdout and no network access or Git write.
This isolates request decoding and validation. It cannot measure registry
or publication latency.

For a 12.6 MB request the local unoptimized builds linked against the same
library used 33,976 and 21,696 KiB peak RSS for public planning, and 34,104
and 21,800 KiB for locked branches, before and after switching to the
bounded reader. Median time rose from 430 to 3,172 ms and 392 to 2,130 ms
respectively under concurrent compilation. Requests below 1 MiB retain
the slice parser. Candidate builds compare the packaged binary with an
independent rebuild of the same revision and enforce a 32 MiB and 2 s
per-case budget on optimized binaries.

A third case now reaches semantic validation of a locked branch. It
pads the original and candidate npm locks with 3 MiB of whitespace each
to hold the parsed graph size constant. Only the unapproved change to
an unrelated root marker must fail. The 6,292,629-byte request must
return the artifact verification error with no output before reaching
Git. Use the same command above to measure complete CLI builds. Run
without the gate for historical debug comparisons.

### Lock validation and ownership

The previous batch path serialized both lockfiles alongside the request
and deserialized both strings. The batch validator now passes references
to the same validators as the wire entry points. A counting writer
enforces the 32 MiB serialized ceiling including escapes and UTF-8.
The manifest and approved metadata still have temporary allocations.
Once validation succeeds the branch command transfers the original
manifest and candidate buffers into the final patch.

An isolated, unoptimized Ohm build linked with mold compared both
paths inside one binary. Each trial ran a new Linux process. After
one warm-up per variant, five pairs ran in alternating order. The
fixture used the npm and Cargo leaves from the lockfile batch tests
and appended spaces to both npm locks. Both variants returned four
verified files. Median process high-water marks were measured with
`wait4`.

| Padding per npm lock | Previous KiB | Borrowed KiB |
| --- | ---: | ---: |
| 1 MiB | 10,640 | 9,216 |
| 3 MiB | 25,036 | 9,808 |

These measurements include the real lock validators and buffer
assembly. Manifest extraction and reconstruction used fixture adapters,
and the workspace and Git checks were excluded. The launcher's memory
floor can obscure differences for smaller inputs. This comparison
does not establish a production RSS limit or a latency improvement.

In a separate ordinary plan with 192 independent manifests the peak
across two different debug builds was 26,596 and 27,252 KiB with the
same output hash. There was no measurable end-to-end RSS improvement
from avoiding a temporary JSON tree for these small individual files.

## Many literal selectors

`python3 -B scripts/policy_scale.py --binary target/release/renovo` measures
4,096 npm rules over the fixed grouping probes. Each rule has one literal
package and one literal manager selector. All package selectors miss.
The input is 564,194 bytes with SHA-256
`8b75564aefd8af2a8dd9925f0445ebd35bc95520ea352a57146d703d07ab0d35`.
CI checks stable output, 20 ungrouped observations, 65,536 KiB peak RSS
and a repeated median below or equal to 2,000 ms.

A local diagnostic used three interleaved runs per build, compiling both
with the same unoptimized Ohm Clippy driver and mold. The old build at
3b7bad5 recorded 97,320 KiB peak child RSS and a 9,991.8 ms median.
With direct ASCII literal comparison and the duplicate-aware JSON reader,
the peak was 25,440 KiB and the median was 386.9 ms. Output bytes matched.
The parser change alone still reached 97,576 KiB. Avoiding compiled glob
sets for individual literals accounted for most of the memory improvement.
These numbers concern one synthetic policy, exclude package managers
and are sensitive to concurrent builds. Use optimized CI observations
when setting service budgets.

The [100fd7d Linux CI run](https://github.com/mkusaka/renovo/actions/runs/52572515598/job/162668039288)
measured the release planner on both layouts. For 4,096 independent jobs
it recorded a 24.55 ms median and 32,328 KiB peak RSS. One file with
4,096 updates recorded 18.19 ms and 33,032 KiB. These measurements
exclude patch generation. The next scale check additionally compares
the full dense patch against an independently constructed manifest and
replans it, requiring zero proposals and zero diagnostics.

## Literal package rules across many dependencies

Run `python3 -B scripts/rule_index_benchmark.py BEFORE AFTER --runs 2`
with two local Linux binaries. Each snapshot contains one npm manifest
with 1,024 distinct packages and one already-current release per package.
The script pairs a no-rules control with a second workload containing
1,024 rules. Each of those rules matches one package by name and restricts
the manager to npm. The lack of new versions keeps manifest editing out
of the comparison. Each pair must produce byte-identical reports.

On plans with at least 16 dependencies and 32 expanded rules, Renovo
indexes positive, plain ASCII singleton `matchPackageNames` selectors.
The index uses the existing case-insensitive literal semantics. Scoped
names containing slashes, regexes, globs, negative selectors, arrays
with several names and unconstrained rules stay on the general path.
Both lists retain original positions so a later wildcard can override
an earlier literal and vice versa. The lookup uses the registry name.
The original matcher still evaluates the local alias, dependency type,
manager and other selectors before applying a candidate. The planner
reuses those results across version selection and the three update
kinds. Version constraints and kind-specific tests remain separate.

Memory includes a position per rule on indexed plans, a lookup table
for distinct literals and a reusable vector of candidate references.
With many distinct singleton names, each dependency can skip unrelated
literal rules. A list containing only globs or the same literal repeated
throughout can still require a full scan per dependency. Differential
tests pair aliases and mixed-case names with the unindexed path and
rotate exact and wildcard overrides through five rule orders.

Local observations on two unoptimized Ohm/mold builds follow. Each
column uses the two repetitions after the first process. Values are
medians for time and maxima for child RSS.

| Dependencies | Rules | Lookup | Wall (ms) | Child CPU (ms) | RSS (KiB) |
| ---: | ---: | --- | ---: | ---: | ---: |
| 1,024 | 0 | Previous | 141.56 | 64.63 | 15,364 |
| 1,024 | 0 | Revised | 78.76 | 38.90 | 15,004 |
| 1,024 | 1,024 | Previous | 2,292.57 | 1,550.45 | 18,240 |
| 1,024 | 1,024 | Revised | 98.25 | 88.47 | 18,116 |

All four cases produced identical output. A separate check used six
rotations of a 98-dependency plan with actual updates, two aliases,
mixed-case literal selectors, negative patterns, a glob and a regex.
Each rotation produced six to ten groups and matched the prior binary
byte for byte. The no-rules control illustrates the variability of
concurrent builds. This small sample supports a reduction in repeated
rule evaluation cost. It cannot establish a general memory improvement
or predict optimized service latency.

The policy scale gate also plans 4,096 npm pins against 4,096 ordered
literal rules. It checks membership of each update exactly once across
two groups, target versions, diagnostics and repeat output hashes before
applying the same 64 MiB and two-second median limits as inspection.
A concurrent unoptimized local trial yielded correct groups at 30,180 KiB
but took 3,648 ms at the median. The optimized hosted run determines
whether the release profile meets the budget.

### Shared configuration in the grouped scale check

`python3 -B scripts/policy_scale.py --binary target/release/renovo` also
runs 4,096 exact updates selected by 4,096 rules and verifies the two
expected groups by package identity. Its original 2,000 ms median and
65,536 KiB child RSS limits apply separately to inspection and grouping.
The CLI now resolves the same config layers and custom managers once
per snapshot. The validated policy is consumed by planning. Four-part
Docker tag validation reuses the selected rules instead of rescanning
the entire list. That Docker guard was inactive in this npm workload.

A local unoptimized Ohm/mold run recorded 379.754 ms and 26,008 KiB for
inspection and 1,064.196 ms and 30,128 KiB for grouped planning. A
separate three-call comparison interleaved the adjacent builds using
the grouped input (SHA-256
`b5fff30a0fe29dc0b95552109fdbeb68e4359c3bd350b9088a5c45723421a5e3`).
All six serialized reports matched byte for byte.

| Configuration handling | Median wall (ms) | Median child CPU (ms) | Peak child RSS (KiB) |
| --- | ---: | ---: | ---: |
| Resolve separately for extraction and planning | 2,034.53 | 1,678.36 | 30,544 |
| Share one resolution | 936.22 | 756.37 | 29,884 |

The measurements include CLI startup, config parsing, extraction, selection,
dry checks and report serialization under variable concurrent load. The
sample cannot isolate the cost of any single function or establish a
production latency target.

### Serialized mixed worker batch

With the tight budget enabled the hosted artifact test also gives the
three worker slots a shared reservation capacity of 128 MiB. Each profile
still requests 128 MiB. This permits one job at a time and must result in
two FIFO stalls and zero outstanding reservations at exit. The test
compares all three generated locks to the wider batch and independently
requests the cgroup counters. Reservation capacity excludes the host,
supervisor, Podman and unrelated tasks. It is not a process RSS limit
for the complete installation.

### Deferred dependency ownership

Candidate groups borrow the input dependency through conflict detection,
deduplication and group-size checks. Only emitted updates clone those
fields. The initial experiment also tried an unstable sort using all
dependency fields and the destination as its key.

A local unoptimized comparison ran four alternating pairs with 4,096
long npm names (112 repeated characters after the prefix and a distinct
numeric suffix), one weekly group and 1.0.0 to 1.1.0 updates. At a minimum
group size of 4,097, peak child RSS went from 21,344 to 19,796 KiB and
median child CPU from 664 to 464 ms. At the exact threshold of 4,096,
both peaked at 22,480 KiB and CPU went from 744 to 889 ms. Both report
hashes matched their respective baselines. Concurrent builds make these
timings noisy. The change targets allocations for held updates and does
not establish a speedup for emitted groups.

A nine-pair repeat confirmed higher CPU time on emitted groups with the
experimental sort (548 to 770 ms). The final version restores stable
sorting and skips sorting when the raw count cannot meet the minimum,
except where a projected group must still be checked for conflicts.
With nine new alternating pairs against the original owned baseline,
held peaks were 21,032 and 20,036 KiB, emitted peaks both 22,560 KiB.
Median CPU time was 656 versus 472 ms held and 1,476 versus 1,402 ms
emitted. Child CPU varied considerably under shared host load, so only
compare builds within a pair of runs. Output hashes were identical.

To reproduce on Linux, run
`python3 -B scripts/candidate_memory.py BEFORE AFTER --runs 9` with
two trusted executable paths. Each row lists baseline then candidate.
The command checks emitted counts and stable hashes in both cases.

### npm development pin preview

The npm v3 preview now releases the first parsed lockfile before parsing
the candidate. A separate check locates only the approved direct root
version literals in the original JSON and compares the unchanged byte
intervals and exact replacements against the native editor's result.
Both graph audits and strict duplicate-key checks still run.

The Linux benchmark uses one development range with a locked package
that depends on every remaining leaf. All edges are synthetic. It measures
`preview-npm-dev-pins` only, with no network access or registry resolution.
One warm-up per executable precedes five alternating pairs. Both
unoptimized builds returned identical report bytes on every run for
each input. Peak RSS is the largest child high-water mark among the
repeated runs. Elapsed and CPU values are medians.

| Package records | Input bytes | Peak KiB before / after | CPU ms before / after | Wall ms before / after |
| ---: | ---: | ---: | ---: | ---: |
| 4,096 | 1,183,714 | 27,096 / 21,116 | 599.4 / 550.1 | 600.8 / 556.6 |
| 8,192 | 2,371,554 | 40,288 / 29,220 | 1,254.2 / 1,116.5 | 1,261.4 / 1,128.6 |

Reproduce with `python3 -B scripts/npm_pin_scale.py --baseline BEFORE --binary AFTER --nodes 4096 --runs 5`
and repeat with 8,192 nodes. The parent process may set a floor on
measured child RSS. Concurrent builds affected timing, and the first
three-pair trial showed higher elapsed times after the change. These
results support reduced memory use. They do not establish a speedup.

### Compact npm graph index

The second comparison starts from the single-lockfile-tree implementation
above. Package lookup and visitation now share a sorted array of borrowed
paths and parsed versions with one visitation flag per entry. Resolution
reuses a path buffer. To reject duplicate names across declaration sections,
the validator checks the previous sections directly instead of allocating
another set. This comparison used the same command and five alternating
pairs, with matching output hashes on both workload sizes.

| Package records | Peak KiB before / after | CPU ms before / after | Wall ms before / after |
| ---: | ---: | ---: | ---: |
| 4,096 | 21,224 / 20,272 | 672.7 / 628.3 | 680.6 / 637.3 |
| 8,192 | 29,484 / 27,740 | 726.0 / 1,257.9 | 727.1 / 1,281.4 |

The larger case showed higher median CPU in the first run. Seven more
alternating pairs restricted to one CPU with `taskset` measured 1,313.3
versus 1,206.6 ms and 29,348 versus 27,744 KiB. CPU varied from 782 to
1,811 ms across individual executions. Both trials support a modest
memory reduction. The timing measurements are inconclusive.

### Nested npm lookups and hoisted peers

`python3 -B scripts/npm_nested_scale.py --baseline BEFORE --binary AFTER --nodes 4096 --levels 16 --runs 3`
profiles a synthetic v3 lockfile with one directly pinned development
range. The root package leads to multiple scoped plugins, with each
plugin pulling in a private chain of dependencies. Every chain member
also requires a shared package and a shared peer installed at the root.
One in four declares a missing optional dependency. The example uses
16 levels including the top installation. The graph verifier checks the
record and edge counts before timing, and an additional 17-level case
must be rejected. The supported graph has at most 16,384 installed nodes,
15 nested path separators and 2,048 bytes per nested path, with an 8 MiB
limit on each parsed JSON document. These are input limits, not latency
guarantees.

The harness records child CPU and peak RSS on Linux. It also samples
the size of the child's named heap mapping every 10 ms. This is a
virtual address range, not a count of live Rust allocations. It can miss
short peaks and excludes separate memory mappings. Samples are read
only from the benchmark's own child, with no paths or addresses reported.
The test alternates executable order after each pair, discards the first
pair and requires identical preview output hashes.

The candidate indexes the sorted names of nested installations. A name
absent from this list can only resolve at the root. All other names
retain the ancestor walk. The original benchmark skipped the requester's
child directory for peer edges. The current verifier checks that directory
first and rejects a matching child, following Arborist's `PEER LOCAL`
rule. This includes optional peers, even if a second edge uses the child
and a compatible version exists at the root. The timed fixture has only
root-installed peers. A separate maximum-depth test keeps
both a local and a root copy reachable, verifies that the incompatible
nearer copy blocks resolution, then checks the compatible alternative.

| Nodes | Levels | Median CPU ms before / after | Peak heap KiB before / after | Peak RSS KiB before / after |
| ---: | ---: | ---: | ---: | ---: |
| 4,096 | 4 | 1,925 / 1,196 | 13,876 / 13,716 | 28,300 / 28,148 |
| 4,096 | 16 | 1,007 / 1,589 | 14,784 / 14,624 | 29,764 / 29,656 |
| 8,192 | 4 | 3,084 / 1,636 | 27,172 / 27,304 | 43,452 / 43,520 |
| 8,192 | 16 | 2,417 / 2,078 | 28,984 / 29,112 | 46,096 / 46,056 |

These unoptimized builds produced identical bytes in three alternating
pairs per case. Doubling the number of nodes roughly doubled the named
heap range. The additional name index has a small memory cost at the
larger size. At 8,192 nodes and 16 levels, the fixture structure implies
172,452 package path probes before and 26,618 after, per graph traversal.
This is a derived count, excluding the new name searches. For a member
at level L, the hoisted dependency originally took L+1 path probes and
the peer took L. Each now takes one. Local child edges already took one.

The separate 4,096-node flat control returned the same bytes over five
alternating pairs, with median CPU 401 versus 317 ms and peak RSS 20,784
versus 20,208 KiB. Timing varied with concurrent host activity, including
a slower 4,096-node deep trial. The smaller number of path probes is
deterministic, but these measurements do not guarantee a speedup.

## Git snapshot and staged review benchmarks

Run the opt-in benchmark with trusted local builds. Git must support
both SHA-1 and SHA-256 repositories. Omit `--baseline` to measure just
one build. The file count is 1 to 256 and the repeat count is 1 to 25.

```sh
python3 -IB scripts/git_scale.py --binary "$CANDIDATE" --baseline "$BASELINE" --files 256 --runs 3
```

The driver creates a disposable repository per object format, with no
remotes, fixed identities and dates, synthetic text files and an
empty home directory. A staged tree differs from the base commit.
An extra working-copy edit must not reach the snapshot. The driver
checks the exact base data and staged commit receipt and requires
byte-identical JSON across all runs and both builds. After each command
series it checks the symbolic HEAD, refs, index bytes and working files.
These checks do not provide a sandbox for untrusted executables.

One warm-up per command and build is excluded. Timed pairs alternate
execution order. Reported median wall time includes process startup,
Git operations and serialization. It excludes fixture preparation,
receipt validation and hashing. JSON output contains counts, timings
and SHA-256 digests of the CLI outputs. It omits executable paths and
file contents. The unit tests use mocks. CI also runs the release binary through
both object formats with 256 files, one warm-up and three timed trials.
Each command must meet the scale gate median limit (5 seconds by default).
The RSS budget applies to the npm planner. Git subprocess memory is
not included. Comparing two binaries remains opt-in.

An earlier local 256-file comparison with three timed pairs measured
staged review before and after batching. SHA-1 medians were 12,147.9
and 174.0 ms. SHA-256 medians were 13,198.0 and 371.7 ms. Both builds
already batched snapshots, whose medians changed from 616.7 to 277.8
ms and from 116.9 to 145.0 ms respectively. The paired receipts were
identical. Shared host load limits timing comparisons. These earlier
measurements do not establish a general snapshot speedup or benchmark
the current revision.

### Staged package manifests with neighboring workspaces

Use `--workspaces` to include sibling pnpm workspace markers and JavaScript
lockfiles in the tracked Git tree. The default workload stays unchanged.

```sh
python3 -IB scripts/git_scale.py --binary "$CANDIDATE" --baseline "$BASELINE" --files 256 --workspaces 8192 --runs 3
```

The default neighboring-workspace mode now stages one nested
`package.json` per target **without a known same-directory lock owner**.
Each target has a tracked parent manifest, and each neighboring tree
contains six tracked paths with a punctuation-prefixed directory suffix.
The additional tracked files are index/commit-only. At the largest input
this is 49,664 tracked paths, 256 parent manifests and 256 changed files.

The earlier optional benchmark staged the same nested manifests while
leaving known same-directory locks unchanged. That shape must now be held
by the pending-stage guard. Do not compare old successful stage timings
with newer rejection timings or claim equivalent progress. To retain the
old input explicitly and measure the new deterministic hold, run:

```sh
python3 -IB scripts/git_scale.py --binary "$CANDIDATE" --files 256 --workspaces 8192 --workspace-stage pending --runs 3
```

This is the historical 49,920 tracked-path fixture (256 changed
manifests, unchanged tracked locks). The timed `stage-check-hold` must
return exact exit1, no stdout and only the constant pending diagnostic;
a success, different diagnostic or changed repository state is a failure.
The baseline option is valid only if both builds implement that same
hold contract; it cannot be used to compare old positive semantics.

An independent positive **paired** workload uses the checked-in
old/new npm graph fixture bytes and stages exact nested manifests
plus their same-directory lock changes (locks remain index-only).
The number of target manifests is limited to128 to preserve the existing
maximum 256 changed paths:

```sh
python3 -IB scripts/git_scale.py --binary "$CANDIDATE" --files 128 --workspaces 8192 --workspace-stage paired --runs 3
```

This has 49,536 tracked paths and 256 changed files at the maximum.
The fixture is a pre-recorded old/new pair, not a new solver/registry run,
nor an attestation of artifact provenance. Both positive modes still
require exact receipt bytes and unchanged HEAD/refs/index/worktree;
the driver writes all additional Git entries in a batch using shared
synthetic/frozen blobs. The default no-workspaces mandatory benchmark
is unchanged. A subsequent actual run is required before assigning any
current performance numbers to these new mode boundaries.

A **historical pre-guard** local comparison isolated the Rust selectors that inspect a
stream of those 49,920 paths. It excluded Git and subprocess startup.
The same 256 targets and unchanged parent and rejection results were
checked on both versions. For each version, 11 timed samples followed
one warm-up. Each sample averaged 10 traversals and the order alternated.
With Ohm Rust at optimization level 2, median elapsed time per traversal
was 36.21 ms before and 18.09 ms after. Individual averages ranged from
9.46 to 103.77 ms before and 5.63 to 35.95 ms after under shared load.
This does not establish end-to-end latency. Borrowing each path's existing
directory separator avoids 16,896 temporary prefix strings per traversal
in this fixture. A mise-only review skips the npm selector entirely.

## Paired grouping worker observations

For each implementation, the compact summary records startup, first
request and repeated median wall time, plus peak RSS, final RSS and the
signed RSS change from the first completed request to the last. The
change includes allocator and runtime effects. A positive delta alone
does not establish a leak. Compare the same workload and repetition
count under similar machine load. Only the Renovo peak is subject to
the configured absolute limit. Each response is limited to one 64 KiB
line under a single 300-second deadline, even when the first byte arrives
immediately and the worker stalls before the newline.

The reference job also sets `--max-upstream-percent 25` on both grouping
fixtures. The worker must stay within 65,536 KiB and one quarter of the
paired upstream peak. Integer products determine acceptance before rounding.
The [initial paired observations](https://github.com/mkusaka/renovo/actions/runs/52705870942/job/163116042052)
were 6,040 vs 466,440 KiB and 6,904 vs 757,784 KiB. This leaves headroom
for host variance. That run failed later in public shadow capture. The
measurement covers resident grouping workers, including their runtimes.
It does not predict service-wide savings or private resolver consumption.

### Sparse job view allocation

The CLI keeps the first update reference inline in each job view and
allocates a vector when that job receives a second update. A sparse
snapshot with one update per job avoids one vector allocation per job.
The inline representation occupies no more space than the previous
vector, and a multi-update view starts its vector with four slots.

The isolation test compares the current views with the former
vector-backed representation for the same 4,096 sparse and dense update
shapes. It requires identical JSON bytes, no per-job vector allocation
for singleton views, and no increase in retained capacity for the dense
view. The capacity count covers the outer view vector and each job's
update vector. It excludes temporary grouping nodes, allocator overhead
and process RSS.

Build the baseline and changed revision with the same release profile,
compiler and linker. On the same idle Linux host, run the paired sparse
controls below. Each comparison requires identical report digests and
records per-child peak RSS and repeated median wall time.

```sh
python3 -B scripts/scale.py "$BASELINE" "$CANDIDATE" --count 4096 --releases 1 --runs 11
python3 -B scripts/scale.py "$BASELINE" "$CANDIDATE" --count 16384 --releases 1 --runs 11
python3 -B scripts/scale.py "$BASELINE" "$CANDIDATE" --dense --count 4096 --runs 11
python3 -B scripts/scale_gate.py --binary "$BASELINE"
python3 -B scripts/scale_gate.py --binary "$CANDIDATE"
```

The matched dense command checks one job with 4,096 updates and also
validates both complete reports against the workload. The scale gate
checks sparse and dense plans separately for each binary, then replays
them concurrently.

### Concurrent planner memory

The Linux scale gate runs two copies each of the 4,096-file sparse and
single-file dense plans. Four threads prepare separate temporary inputs,
wait at a barrier and launch planners with empty environments. Each report
must match the byte digest of its audited serial plan. Each child retains
the same RSS limit as the serial gate (64 MiB by default). The output pipe
is capped at 8 MiB per child and the deadline remains 60 seconds.

The reported peaks follow sparse, dense, sparse, dense order. Their sum is
a conservative budget estimate for these processes. It can double-count
shared pages and combine peaks reached at different times. Scheduling
after the barrier is up to the host. This test excludes the driver, job
workers and registry traffic. Measure simultaneous cgroup usage separately
when provisioning a production host.

For a simultaneous Linux observation, run
`python3 -B scripts/parallel_memory.py --binary target/release/renovo`
with a trusted build and readable child `smaps_rollup` entries. This
separate diagnostic checks two serial reports first. Between sweeps it
drains nonblocking output pipes, hashes the bytes and aborts on a report
over 8 MiB. Sampling and report collection share a 60-second deadline.
Each sweep reads RSS and proportional set size (PSS) for each of the four
child processes, rejecting incomplete sweeps. PSS apportions shared
pages among mappings. The sampler requires all four reports to match the
audited digests and at least one complete overlapping sweep. It reports
the highest observed sum of each metric independently. Reads are sequential
and can miss short peaks. The 2 ms interval after each sweep allows for
report collection. Kernel memory, temporary input storage and the driver
are outside the measurement.

Three local debug trials with 4,096 updates per process produced these
observations. No production limit was inferred from these trials.

| Trial | Complete sweeps | Sampled peak total PSS (KiB) | Sampled peak total RSS (KiB) |
|---|---:|---:|---:|
| 1 | 57 | 30,666 | 74,976 |
| 2 | 38 | 30,127 | 74,196 |
| 3 | 82 | 33,371 | 78,244 |

### Workspace contention

Run `python3 -B scripts/parallel_memory.py --binary target/release/renovo --workspace`
for a concurrent observation of four distinct [ownership profiles](#internal-npm-ownership-profiles).
The command audits `mixed-internal`, `wide`, `unnamed` and `dense`
serially, then launches one planner per snapshot. It checks the byte
digest of every concurrent report against its own serial result.
The result identifies declaration counts by profile. Only the mixed plan
expects edits. The same complete-sweep, timeout and memory-accounting
limits apply. Very fast no-update plans may finish before an overlapping
sample is available. Such runs produce an error and no measurement.
This optional workload leaves the serial scale gate unchanged.

### Mixed manager contention

Add `--mixed` to the parallel memory command to run four simultaneous
planners with 4,096 updates each. Two plans place npm, Bundler, Cargo
and Dockerfile manifests in each of 1,024 directories. The other two
use a separate directory per manager. Each manifest refers to the same
package name. Four different target versions distinguish the sources.
The serial audit checks every manager, workspace, file, source and
version in the common group before comparing concurrent report bytes.

A local debug build with SHA-256 prefix `00dc5db9` produced 128 complete
overlapping sweeps. The peak observed total PSS was 31,855 KiB and peak
observed total RSS was 75,548 KiB. This measures grouped planning only.
It does not measure four package installations, private workers or
memory enforced by a container runtime.

### Per-dependency series selection

The planner keeps a single winning release inline. If another series
appears, it transfers the first entry into the ordered map and switches
to map entry updates for the rest of the dependency. This avoids a map
node allocation for the single-series case at the cost of space for
one candidate on the stack. The stable final update sort is unchanged.
An exhaustive small replay compared 15,552 inputs against the previous
map, including strict first-wins and last-wins ties.

A local optimized Ohm microbenchmark processed 180,000 independent
sets of eight offers per child. Each key contained a borrowed label,
a cycling series number and a fixed integer. Values held four integers
and two borrowed labels. Seven alternating pairs produced these median
child CPU times. The output rank sums agreed in every pair.

| Series per set | Original map (ms) | Inline then map (ms) |
|---:|---:|---:|
| 1 | 51.26 | 26.95 |
| 2 | 54.36 | 39.84 |
| 8 | 158.96 | 111.89 |

The host was busy. One original eight-series observation exceeded
1,500 ms. These timings exclude parsing, real version comparison,
group rendering and publication. The allocation behavior motivates
the change. End-to-end profiling remains necessary.

### Full CLI rejection controls at a40817ef

The [Linux x86-64 preview job](https://github.com/mkusaka/renovo/actions/runs/52761785133/job/163304125306)
ran the packaged executable and an independent build of the same revision.
Each pair below follows that order.

| Control | Input bytes | Peak KiB | Median ms |
| --- | ---: | ---: | ---: |
| Candidate | 6,292,629 | 22,304 / 22,304 | 19.50 / 19.20 |
| Public | 12,601,598 | 22,304 / 22,304 | 26.82 / 26.86 |
| Locked | 12,601,567 | 22,304 / 22,304 | 27.19 / 27.02 |

All three controls passed. Identical peaks may reflect the process launch
floor. This comparison tests reproducibility on one runner. It cannot
measure the change between revisions or establish a memory advantage over
Renovate. Keep the isolated ownership measurement separate.

The matching [ARM64 preview](https://github.com/mkusaka/renovo/actions/runs/52761785133/job/163304124885)
also passed. Its peak was 21,012 KiB in both builds on all three controls.
Candidate medians were 31.31 and 37.61 ms, public 56.02 and 55.75 ms,
locked 43.66 and 56.12 ms. Runner timings are observations only.

### Docker ordering inspector

The original decoder materialized all candidate slices before checking
page limits. The revised decoder borrows the current tag and the leading
candidate. It stores one position per completed page. Both versions
retain the bounded input bytes.

| Literal request | Bytes | Previous median KiB | Streaming median KiB |
| --- | ---: | ---: | ---: |
| 16 pages of 16,380 candidates | 1,048,449 | 6,404 | 2,304 |
| One rejected page of 262,140 candidates | 1,048,569 | 6,272 | 2,304 |

Five Linux runs per input and build used the production ordering module
and marker comparator in a standalone Ohm harness with mold and opt-level
1. Each page uses current tag `1` and repeated candidate `2` without extra
whitespace. The harness writes the JSON positions or a fixed denial.
Both builds selected the last occurrence in each accepted page and
rejected the large page. The marker replay agreed on 9,000 pages and
691 fixed cases matched the expected positions or equivalent tag names.

The first child-resource measurement returned 48,496 KiB everywhere,
including the parent process launch footprint. For the table, fill a
pipe before attaching it to stdout. Wait until the input file offset
reaches EOF and the child sleeps on output, sample its Linux VmHWM,
drain the pipe and verify the complete output and exit status. This
isolates the loaded executable and excludes the Python launcher.
These figures measure the inspector only, outside normal planning.

### Measuring the envelope launch floor

The envelope comparison now starts a small isolated Python worker with
site initialization disabled. This process imports only the modules
needed for process accounting before it calls the candidate with an
empty environment. The worker follows each request with a separate
`/bin/true` invocation. `launch_control_kib` reports the maximum no-op
peak per binary. The original peak remains unadjusted. Both peaks must
stay within 32 MiB. Only the candidate call contributes to the 2,000 ms
median gate. The existing status, exact diagnostic and empty stdout
checks still apply.

On a contended Linux host the same historical debug binary in both
slots produced the following two-run peaks, including warmup.

| Request | First slot KiB | Second slot KiB | Launch control KiB |
| --- | ---: | ---: | ---: |
| Candidate | 32,404 | 34,992 | 7,040 |
| Public | 20,328 | 18,780 | 7,040 |
| Locked | 20,212 | 19,788 | 7,040 |

The second candidate slot exceeded the budget and all timed runs
exceeded 2 seconds. This local trial validates the measurement path.
It cannot qualify a release or estimate a change between revisions.
Repeat on both native release builds before comparing the new results
with the earlier preview.

### Provider response memory gate

The reference job runs `target/release/examples/provider_memory` three
times per mode with `--gate`. Each sample starts a fresh process.
The maximum Linux VmHWM is 12 MiB for the unsorted input and 24 MiB for
the sorted inventory. Both ceilings leave room above the initial isolated
measurements in [the protocol notes](protocol.md). All six invocations
must return the expected semantic outcome and a positive measurement
within budget. Omit the flag to observe an experimental build above the
ceiling. This checks the Rust client with a synthetic in-process transport.
External runtimes, registry memory and system-wide concurrency are separate.

### Concurrent plan launcher isolation

The scale gate prepares two independent copies of both the 4,096-job
and single-job snapshots before measurement. Their four descriptors enter
a fresh Python launcher under `-I -S`. The launcher clears descriptor
inheritance before it starts four threads. Each plan receives only its
assigned snapshot on stdin, an empty environment and the existing bounded
output pipe. All four output digests must match the serial runs. The
64 MiB per-child ceiling still applies without subtraction.

Linux wait4 includes the pre-exec footprint. In the [ARM64 preview](https://github.com/mkusaka/renovo/actions/runs/52779243584/job/163363614346)
for ec7b9f24, all four children reported exactly 32,116 KiB. A local paired
experiment changed only the launcher and retained the same historical
debug executable, fixture bytes and output hashes. Each row is one
four-child run. The second condition deliberately kept an additional
32 MiB live in the fixture generator.

| Parent condition | Original child peaks (KiB) | Isolated child peaks (KiB) |
| --- | --- | --- |
| Normal | 28,304 each | 20,084 / 20,628 / 20,144 / 20,544 |
| Additional 32 MiB | 65,508 each | 20,188 / 20,960 / 20,128 / 20,548 |

This reduces measurement contamination. It does not demonstrate a planner
allocation improvement. The new launcher retains its own nonzero baseline.
The sum of separate peaks does not measure simultaneous memory. For
overlapping PSS samples use `scripts/parallel_memory.py`.

### Linux release archive memory

A local paired run used 12 MiB of deterministic pseudo-random bytes
for packaging. Verification used a synthetic ELF header followed by
pseudo-random bytes for the same total size. These fixtures measure
buffering and are never executed. Each path ran once in a fresh Python
process on the same host. Values are Linux process high-water marks.

| Path | Whole-buffer KiB | Streamed KiB | Equality check |
| --- | ---: | ---: | --- |
| Build preview | 38,280 | 13,964 | Archive and checksum files compared byte for byte |
| Check preview | 39,040 | 14,592 | Equal digest of the complete JSON result |

Both CLIs now stream the executable and archive. The verifier keeps
enough overlap to check forbidden build prefixes at a 64 KiB boundary.
A reported success still requires the complete compressed digest, one
gzip member, canonical tar headers and padding, and exact comparison
with the local build. The packager stages both outputs before replacing
either file. The two renames are separate operations. Always verify the
checksum before consuming the pair. The numbers do not predict production
compression ratios or runtime planner memory.

### Four-planner memory budget

The scale check rejects a four-child sum above 196,608 KiB by default
(`--max-total-kib`). This CI regression threshold allows three full
64 MiB child budgets across the four processes. It leaves headroom over
the historical ARM64 sample of 128,464 KiB and catches uniform growth
below the per-child ceiling. Both bounds are inclusive and independent.
Shared mappings can be counted more than once and peak times may differ.
Use overlapping PSS samples and cgroup observations to size a deployment.

### Read-only contention rehearsal

To replay a reviewed snapshot with four copies of the same input,
run the standalone shadow driver from the repository root on Linux.

```sh
python3 -B scripts/shadow.py fixtures/oracle --binary target/release/renovo \
  --max-rss-kib 65536 --max-median-ms 2000 --max-total-kib 196608
```

Each serial audit verifies the pinned revision, reference decisions,
diagnostics, repeatability and budgets before running the four planners.
Each concurrent report must reproduce the audited bytes within 16 MiB.
The output contains case numbers and measurements only. The combined
limit checks summed process peaks. Choose actual budgets from operator
measurements. This optional rehearsal does not change the approval
fingerprint or the activation path.

### Bounded permit decoding and report replay

The public reader enforces the existing 32-permit ceiling while decoding.
The supervisor independently checks it before authorizing a lookup.
The two isolated Ohm builds used the same snapshot decoder and public
permit type with unrelated payload types stubbed. The baseline removed
only the early ceiling. Five Linux process launches per input read
VmHWM after decoding and before dropping the returned permits.

| Permit rows | Input bytes | Median baseline KiB | Median with ceiling KiB |
| --- | ---: | ---: | ---: |
| 32 | 1,817 | 1,436 | 1,416 |
| 131,072 | 7,077,977 | 23,736 | 2,368 |

The oversized sample repeated a synthetic row. It was never eligible
for a registry operation. This trial measures only parsing. The small
difference at 32 rows is within the observed variation.

The bounded benchmark validates the initial JSON report. It streams
subsequent reports into a SHA-256 comparison under the same output
limit. The four-worker launcher also hashes chunks as they arrive.
For a separate five-run Linux trial, pipe 8 MiB of spaces through
`/bin/cat -` using `benchmark.run_plan` with an 8 MiB output limit.
Start Python tracemalloc immediately before each call and record its
peak before checking the digest. Median traced allocation was 9,058,340
bytes with buffered capture and 137,534 bytes with streaming. All ten
digests matched. The payload isolates capture overhead. These figures
exclude child RSS and do not estimate production planning memory.

### Lifetime of the initial snapshot buffer

The streaming path releases its 1 MiB prefix after the last buffered
chunk is copied, before reading the remaining input. The regression
test checks zero retained capacity at that point. A second test places
a four-byte UTF-8 scalar across the boundary at five positions and
checks both a valid escape and rejection of a trailing JSON value.

A local Linux experiment used the same Ohm compiler, mold, decoder and
12 MiB ASCII configuration string for both variants. The small test
program decoded a single string field, checked every byte and exited.
Pair order was original first, revised first, original first. Each value
is a fresh child's wait4 peak RSS in KiB.

| Prefix handling | Pair 1 | Pair 2 | Pair 3 | Median |
| --- | ---: | ---: | ---: | ---: |
| Retained by chained cursor | 26,688 | 26,916 | 27,036 | 26,916 |
| Released on final copy | 25,936 | 26,068 | 25,936 | 25,936 |

The 980 KiB difference in medians applies only to this isolated decoder
workload. No planner, resolver or worker ran in these processes.

## Public versioning and declaration controls

The offline replay uses the existing Ruby, Cargo and Go stages with a
prepared Renovate checkout. Keep the project files at their pinned hashes.
No stage installs the public projects or queries a package registry.

* Ruby checks nine literal requirements from the reviewed Gemfile and
  confirms the chosen versions against its lock. Pinned Renovate extracts
  the individual source lines and computes replacement values for a fixed
  catalog. The shadow runner compares one explicitly configured group
  against the complete input and repeats the plan three times. The
  reference covers declaration values, not independent group selection.
* Cargo compares two three-part versions in the target-specific sections
  of `lunox` against unchanged and synthetic patch targets. The empty
  dependency set in `remelt` serves as a negative control.
* Go selects one direct requirement from each of `gtok`, `modi` and
  `trending`. It compares the unchanged and next-patch choices in isolated
  module declarations, preserving the version prefix and module path.

The candidate versions are test inputs. These checks provide no evidence
of registry availability, transitive resolution or production capacity.

### Synthetic overlap and output capture checks

These observations used four Python child processes that produced
deterministic bytes on a shared Linux host. Five matched pairs alternated
the order of the file and pipe samplers. Times cover process startup,
sampling and output verification. Parent CPU excludes the children.

| Report sizes (MiB) | Median wall time, file / pipe (ms) | Median parent CPU, file / pipe (ms) | File-backed stdout, file / pipe (MiB) |
|---|---:|---:|---:|
| 2, 2, 2, 2 | 293 / 338 | 100 / 128 | 8 / 0 |
| 2, 4, 6, 8 | 359 / 699 | 151 / 163 | 20 / 0 |
| 16, 16, 16, 16 | 448 / 503 | 201 / 283 | 64 / 0 |

The pipe sampler removed file-backed output and used more parent CPU in
these trials. Timing ranges overlapped. This experiment exercises report
capture only and cannot establish planner speed or production capacity.

To repeat the workload, compare the file-backed sampler at
[`6c61877`](https://github.com/mkusaka/renovo/commit/6c618776d803c1cc6f79fd04ba8f7b0083e2a95a7463c7bff3e1d5f56ff2c046)
with the pipe-backed sampler at
[`1e5752e`](https://github.com/mkusaka/renovo/commit/1e5752e450910505c2717596d21ce599b8315eaaeb315ec9ecc676bee15cfcf3).
Call each sampler's `observe` with the Python executable and four
input/digest pairs. In a disposable directory use a Python script named
`plan` as the child program. Each child reads the requested byte count,
waits 20 ms, writes that many ASCII x bytes in chunks of at most 64 KiB,
then waits 60 ms before exiting. Compute each expected digest over the
entire requested output. Use an 8 MiB limit for the first two workloads
and 16 MiB for the last. Measure elapsed time with a monotonic clock
and parent user plus system CPU with `getrusage(RUSAGE_SELF)`.

### Four public projects in one batch

The [mixed performance driver](../scripts/public_mixed_performance.py)
combines npm and Actions, Go, Cargo and Ruby. Each of the four children
receives a different project. Stage the public corpus first, then run
the following on Linux with two trusted Renovo builds.

```sh
python3 -B scripts/public_mixed_performance.py "$SNAPSHOTS/corpus" \
  --frozen-catalog fixtures/public-mixed-catalog.json \
  --baseline "$BASELINE" --binary "$CANDIDATE" \
  --max-rss-kib 65536 --max-serial-ms 2000 --max-total-kib 196608 \
  --max-concurrent-ms 2000 --repeats 5
```

The [catalog](../fixtures/public-mixed-catalog.json) was captured with
the extraction logic at `984cbf4` using `public_performance.prepare`.
Its 43 release lists use synthetic probes. They do not establish
registry parity. The input hashes also bind the public files and planner
configuration. Review any new input hashes separately before comparison.
The candidate cannot choose releases at measurement time.

Each serial plan must contain updates and no warnings. The two builds
must produce identical reports on all four inputs before concurrent
measurement starts. Each concurrent report must then match the
corresponding serial digest. The serial time ceiling applies to each
single run. The largest sum of child peaks can include inherited launcher
memory and does not measure the instantaneous footprint of a fleet.

Optionally pass `--max-concurrent-ms 2000` to bound the elapsed time of
each concurrent planner in both builds. The comparison uses elapsed
nanoseconds before display rounding. A duration exactly equal to the
limit passes. The time limit for serial plans remains separate. Omitting
the option keeps concurrent durations observational. Use limits reviewed
for the intended environment before drawing a capacity conclusion.

Use `--repeats 5` for five paired rounds. The baseline runs first in
the first round, and the driver alternates the order in both the serial
and concurrent phases. It stages the frozen inputs once, compares every
report against the first round, and checks both executables after each
pair. Repeated output shows the minimum, median and maximum for each
metric by build and phase. Omitting `--repeats` gives one pair and the
single-run report. The concurrent time statistic summarizes the slowest
child in each batch. The serial statistic summarizes the slowest of four
serial calls per round.

A five-round Linux x86-64 run with the local `candidate-ohm` baseline
and `candidate12` build passed all example limits with matching reports.

| Metric | Baseline median (range) | Candidate median (range) |
| --- | ---: | ---: |
| Largest concurrent child RSS (KiB) | 12,544 (12,416–12,544) | 12,416 (12,288–12,544) |
| Sum of four concurrent child RSS peaks (KiB) | 49,664 (49,408–49,920) | 49,664 (48,896–49,920) |
| Slowest concurrent child (ms) | 7.404 (4.113–12.609) | 9.377 (8.008–24.417) |
| Largest serial child RSS (KiB) | 19,292 (19,292–19,292) | 19,292 (19,292–19,292) |
| Slowest serial child (ms) | 8.626 (5.329–14.339) | 6.617 (3.623–8.508) |

The timing ranges overlap. These observations describe the four frozen
public cases on one host. They do not establish a performance change or
size a deployment.

### Sample memory as planner children finish

`observe_tail` keeps sampling after the first child exits. It checks
all four reports and summarizes completed procfs sweeps by the number of
children still running. Run the example from the repository root on Linux
with the public shadow pairs already exported and the corpus already staged.
Here `PUBLIC_SHADOW` is the 16-pair export directory and `SNAPSHOTS` is the
staging root containing `corpus`.

```sh
PYTHONPATH=scripts python3 -B - "$CANDIDATE" "$PUBLIC_SHADOW" "$SNAPSHOTS/corpus" <<'PY'
import json
from pathlib import Path
import sys

from compare import load, require
from parallel_memory import audited, observe_tail
from public_mixed_performance import PROJECTS, serial, snapshots
from rollout_shadow import PUBLIC_SHADOW_PIN, bind, corpus, inventory
from scale import dense_fixture, verify_dense
from shadow import OUTPUT_LIMIT, audit_with_digest
from workspace_scale import check_ownership, ownership

binary, shadow, public = (Path(arg).resolve(strict=True) for arg in sys.argv[1:])
data, count, declarations = ownership("pnpm-age")
cases = [
    audited(binary, data, check_ownership, "pnpm-age", count, declarations),
    audited(binary, dense_fixture(4096), verify_dense, 4096),
]
approval, pins = inventory(shadow, 65536, 2000)
require(approval == {"cases": 16, "sha256": PUBLIC_SHADOW_PIN})
pairs = corpus(shadow)
try:
    data, reference = next(pairs)
finally:
    pairs.close()
require(bind(data, reference) == pins[0])
report, digest = audit_with_digest(data, load(reference), str(binary), 3, 65536, 2000)
require(report["differences"] == report["warnings"] == 0 and not report["over_budget"])
cases.append((data, bytes.fromhex(digest)))
go = snapshots(public, Path("fixtures/public-mixed-catalog.json"))[PROJECTS.index("trending")]
digests, _ = serial(binary, (go,), 65536, 2000)
cases.append((go, bytes.fromhex(digests[0])))
for _ in range(5):
    print(json.dumps(observe_tail(binary, cases, output_limit=OUTPUT_LIMIT), sort_keys=True))
PY
```

Five local runs with `candidate15` produced these aggregates.

| Active children | Complete sweeps | Largest sampled RSS sum (KiB) | Largest sampled PSS sum (KiB) |
| ---: | ---: | ---: | ---: |
| 4 | 6 | 16,772 | 7,684 |
| 3 | 0 | — | — |
| 2 | 29 | 24,268 | 16,858 |
| 1 | 330 | 12,640 | 11,901 |

A missing width means no complete sweep captured it. Reads are
sequential and can miss brief peaks even while membership is stable.
Sampled maxima can occur at different instants. Each sum includes only
the active planner children, excluding launcher and system memory.
This optional observation adds no release or activation gate.

### Compare builds under mixed workspace contention

This local comparison runs four synthetic workspace controls together.
They cover mixed internal edges, a wide workspace, a dense declaration
cycle and pnpm age grouping. Run from the repository root with two
trusted builds. Each serial audit checks the expected plan structure,
and the comparison requires identical inputs and report digests before
launching any concurrent batch.

```sh
PYTHONPATH=scripts python3 -B - "$BASELINE" "$CANDIDATE" <<'PY'
import json
from pathlib import Path
import sys

from compare import require
from parallel_memory import NoOverlappingSample, audited, observe_tail
from public_performance import executable, verify_executable
from scale_gate import concurrent_batch
from workspace_scale import OUTPUT_LIMIT, check_ownership, ownership

profiles = ("mixed-internal", "wide", "dense", "pnpm-age")
inputs = [ownership(profile) for profile in profiles]
builds = [executable(Path(arg)) for arg in sys.argv[1:]]
audits = [
    [audited(binary, data, check_ownership, profile, count, declarations)
     for profile, (data, count, declarations) in zip(profiles, inputs, strict=True)]
    for binary, _, _ in builds
]
require(audits[0] == audits[1])
cases = audits[0]
for pair in range(7):
    for index in ((0, 1) if pair % 2 == 0 else (1, 0)):
        binary, _, version = builds[index]
        usage = concurrent_batch(binary, [(data, digest.hex()) for data, digest in cases], 65536,
                                 max_total_kib=196608, max_concurrent_ms=2000, output_limit=OUTPUT_LIMIT)
        try:
            overlap = observe_tail(binary, cases, output_limit=OUTPUT_LIMIT)
        except NoOverlappingSample:
            overlap = {"by_active_count": {}}
        verify_executable(binary, version)
        print(json.dumps(dict(pair=pair + 1, build=("baseline", "candidate")[index],
                              sum_child_peaks_kib=usage["sum_child_peaks_kib"],
                              slowest_ms=usage["slowest_ms"], **overlap)))
PY
```

Seven local Linux x86-64 pairs with `candidate12` as baseline and
`candidate15` as candidate passed the example limits. Each accounting
method checked 56 planner reports across the two builds. Every active
width was sampled at least once in each round. The sampled columns
summarize the maximum observed within each round.

| Metric | Baseline median (range) | Candidate median (range) |
| --- | ---: | ---: |
| Sum of individual child RSS peaks (KiB) | 50,572 (50,224–50,772) | 49,664 (49,164–49,664) |
| Slowest concurrent child (ms) | 152.906 (141.064–174.772) | 150.589 (135.088–173.433) |
| Four active children, sampled RSS sum (KiB) | 40,892 (32,620–42,356) | 37,048 (33,704–37,864) |
| Four active children, sampled PSS sum (KiB) | 19,088 (15,464–19,502) | 18,545 (16,577–19,013) |
| One active child, sampled RSS (KiB) | 13,220 (12,872–13,340) | 12,444 (12,308–12,616) |
| One active child, sampled PSS (KiB) | 12,501 (12,154–12,623) | 11,725 (11,591–11,899) |

Both builds recorded 26 complete four-child sweeps. The baseline and
candidate recorded 362 and 369 one-child sweeps respectively. The wall
time ranges overlap, and sampled memory depends on sweep timing. These
synthetic controls complement the shorter public workloads. They do not
set deployment resource limits.

### Compare mixed arrivals with a pnpm-age burst

Reuse the four audited workspace fixtures above. Compare one of each
with four copies of the pnpm-age fixture to test correlated arrivals.
Run on Linux with the same trusted build in both cases.

```sh
PYTHONPATH=scripts python3 -B - "$CANDIDATE" <<'PY'
import json
from pathlib import Path
from statistics import median
import sys

from parallel_memory import NoOverlappingSample, audited, observe_tail
from public_performance import executable, verify_executable
from scale_gate import concurrent_batch
from workspace_scale import OUTPUT_LIMIT, check_ownership, ownership

binary, _, version = executable(Path(sys.argv[1]))
cases = []
for profile in ("pnpm-age", "mixed-internal", "wide", "dense"):
    data, count, declarations = ownership(profile)
    cases.append(audited(binary, data, check_ownership, profile, count, declarations))

for label, batch in (("mixed", cases), ("pnpm-age", cases[:1] * 4)):
    usage, sweeps = [], []
    for _ in range(5):
        usage.append(concurrent_batch(binary, [(data, digest.hex()) for data, digest in batch],
                                      65536, max_total_kib=196608, output_limit=OUTPUT_LIMIT))
        try:
            sample = observe_tail(binary, batch, output_limit=OUTPUT_LIMIT)["by_active_count"].get("4")
        except NoOverlappingSample:
            sample = None
        if sample is not None:
            sweeps.append(sample)
    verify_executable(binary, version)
    report = dict(workload=label, batches=len(usage),
                  max_sum_child_peaks_kib=max(row["sum_child_peaks_kib"] for row in usage),
                  median_slowest_child_ms=median(row["slowest_ms"] for row in usage),
                  complete_four_child_sweeps=sum(row["complete_sweeps"] for row in sweeps))
    if sweeps:
        for key in ("sampled_peak_sum_rss_kib", "sampled_peak_sum_pss_kib"):
            report[key] = max(row[key] for row in sweeps)
    print(json.dumps(report, sort_keys=True))
PY
```

One local run on `candidate19` verified every report in five batches per
workload and measurement lane.

| Measurement | Mixed arrivals | pnpm-age burst |
| --- | ---: | ---: |
| Maximum sum of individual child RSS peaks (KiB) | 49,664 | 50,932 |
| Median of the slowest child per batch (ms) | 167.572 | 246.159 |
| Complete four-child sweeps | 25 | 294 |
| Maximum sampled four-child RSS sum (KiB) | 38,764 | 50,916 |
| Maximum sampled four-child PSS sum (KiB) | 19,187 | 26,185 |

The sampler observed higher RSS and PSS sums during the burst. Its
longer overlap also gave it more opportunities to catch a peak.
The child peak sums and sampled sums measure different quantities.
These synthetic controls use a single local build and host and leave
the existing resource limits unchanged.

### Track planner contention across builds

Run the trend driver on the same idle Linux host with an unchanged
baseline and the candidate under review. It compares mixed workspace
arrivals with a burst of four pnpm-age plans. Both builds receive the
same fixture bytes, and every concurrent report must match the serial
report exactly. Each round alternates which build runs first.

Keep the JSON alongside the host identity and measurement date.
Compare runs with the same baseline hash and profile set. Check the
ranges of summed child RSS peaks and slowest-child times before
interpreting their medians. Summed child peaks include individual
high-water marks and can reflect launcher memory. They do not
measure the instantaneous footprint of the concurrent planners.

From the repository root, run:

```sh
python3 -B scripts/burst_trend.py "$BASELINE" "$CANDIDATE" --rounds 5
```

### Raw and compressed preview size limits

The [release guide](release.md) describes the authenticated archive
inputs. Packaging applies the 64 MiB limit independently to the raw
executable and the compressed archive. A maximum-sized raw input can
exceed the compressed limit after gzip framing and packaging metadata.

Run this probe from the repository root with a trusted `RENOVO` executable.
It uses the package writer and release metadata, and reports the archive
byte count without publishing an artifact.

```sh
PYTHONPATH=scripts python3 -B - "$RENOVO" <<'PY'
import json
from pathlib import Path
from random import Random
import sys
from tempfile import TemporaryFile
from package import write_archive

limit = 64 << 20
metadata = (Path("Cargo.lock").read_text(), Path("LICENSE").read_bytes(),
            Path("README.md").read_bytes())


class Synthetic:
    def __init__(self, random=None):
        self.remaining = limit
        self.random = random

    def read(self, size=-1):
        count = self.remaining if size < 0 else min(size, self.remaining)
        self.remaining -= count
        return bytes(count) if self.random is None else self.random.randbytes(count)


def measure(label, source, size):
    with TemporaryFile() as archive:
        write_archive(archive, source, size, *metadata)
        print(json.dumps(dict(input=label, raw_bytes=size, archive_bytes=archive.tell(),
                              within_archive_limit=archive.tell() <= limit)))


binary = Path(sys.argv[1])
with binary.open("rb") as source:
    measure("local preview", source, binary.stat().st_size)
measure("zero filled", Synthetic(), limit)
measure("seeded high entropy", Synthetic(Random(22)), limit)
PY
```

| Input | Raw bytes | Archive bytes | Within compressed limit |
| --- | ---: | ---: | --- |
| Local x86-64 preview | 13,744,152 | 4,581,812 | Yes |
| Zero-filled fixture | 67,108,864 | 78,595 | Yes |
| Seeded high-entropy fixture | 67,108,864 | 67,143,539 | No |

The high-entropy archive exceeded the cap by 34,675 bytes. This probe
calls the streaming writer directly so it can measure that rejected
archive. The packaging command rejects it before publication. The
synthetic inputs test size accounting only. They do not exercise
executable verification, signing, or activation. Compressed counts can
change with executable contents, package metadata, and compressor
version.

### Local Linux measurements for 5028d6a9

The x86-64 preview built with Ohm passed both three-run memory gates
against 78019750. The 192-manifest workload used 12,601,541 input bytes
and produced identical reports. The previous and candidate peaks were
20,756 and 20,492 KiB. Their median times were 128.54 and 126.98 ms.
The candidate's largest peak across the candidate, public and locked
envelopes was 15,864 KiB. The launcher control measured 7,296 KiB.

Three independent invocations of `scripts/parallel_memory.py` sampled
four concurrent planner processes each on the same candidate.

| Mode | Complete sweeps | Peak sampled sum PSS (KiB) | Peak sampled sum RSS (KiB) |
| --- | ---: | ---: | ---: |
| Default | 6 | 24,242 | 45,712 |
| Mixed | 8 | 21,794 | 43,040 |
| Workspace | 3 | 19,083 | 36,376 |

These short local samples can miss peaks between observations. They
exclude any external scheduler and service processes. Resource approval
for a deployment still requires representative work and limits measured
on the target host.

### Sampled memory occupation and verified batch throughput

Use the existing source-bound workspace and public performance probes with
the optional `--sample-cost` lane:

~~~sh
python3 -B scripts/parallel_memory.py --workspace --sample-cost --binary "$BINARY"
python3 -B scripts/public_mixed_performance.py "$CORPUS" \
  --frozen-catalog fixtures/public-mixed-catalog.json --baseline "$REFERENCE_BINARY" \
  --binary "$BINARY" --max-rss-kib 65536 --max-serial-ms 2000 \
  --max-total-kib 196608 --repeats 3 --sample-cost
~~~

Each batch must still produce the previously verified report digest in input
order. The sample-cost lane measures elapsed time from launch through all
verified child exits and reports verified plans per second. It integrates
RSS and PSS using trapezoids between consecutive successful procfs sweeps
of exactly the same live child population, dropping intervals over 50 ms
and any interval crossing an exit, a failed sweep or an image mismatch.
It reports the measured interval count and window duration. Lack of a
complete interval produces a null GiB-seconds estimate, not zero. The
public comparison uses an additional separately audited batch; it retains
each round without aggregating partial windows from different populations.

These are partial sample estimates, not complete lifetime memory cost or
an upper bound on resource consumption. Keep the existing individual and
combined peak budget gates. Measure representative workloads with sufficient
sample coverage and without unrelated compilation before drawing a capacity
conclusion.

An instrumentation check using the same local stable release executable
on 2026-12-31 measured four exact workspace reports in 115.37 ms
(34.67 plans/s), with 18 accepted intervals covering 60.25 ms. Sampled RSS
and PSS integrals were 0.001586 and 0.000971 GiB-seconds for just those
intervals. Two paired rounds on the four public projects, comparing this
same executable to itself, verified all report digests but left most
memory-cost estimates null because the workloads exited rapidly. The
shared machine was compiling other work at the time. These results check
measurement behavior and missing-data handling, not a performance gain.

### Paired exact native previews: public and large mixed workloads

Compare the independently verified, path-remapped official stable
1.101.0/mold Linux release builds:

- Baseline source `b5a8606639f71fc2a9128f0027e60c13f8df3eb93e3d8fd7571db0b1c3d90fd4`,
  executable SHA-256
  `ea0fd17cb5b71465dfcf6720718034375909803e9d8f7c128293d414f2d4aeca`.
- Candidate source `177805206f4c9b088996e841ef131ea7fb9c8d9ab115a99d8ab120df5fde4cac`,
  executable SHA-256
  `ab12d8336c02486d3b7168bc71f252793e46b296c0a4442836e9022d1e8e767e`.

The [paired driver](../scripts/paired_planner_performance.py) used the
exact 16 audited public npm snapshot/reference pairs (commitment
`1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be`)
and four audited synthetic 4,096-update inputs: sparse npm, dense npm,
colocated mixed managers and separated mixed managers. Both builds
consumed identical frozen bytes, and each of the twenty fixtures
produced identical checked report bytes. Subsequent measurements
required matching digests and did not include reference/fixture
validation in measured child times.

```sh
python3 -B scripts/paired_planner_performance.py "$PUBLIC_SHADOW" \\
  --baseline "$BASE" --candidate "$CANDIDATE" \\
  --baseline-digest "$BASE_SHA256" --candidate-digest "$CANDIDATE_SHA256" \\
  --rounds 4 --sample-rounds 2
```

A 36-second coordinated local quiet slot (13:56:59–13:57:35 UTC,
2026-12-31) paused the other development lanes, but cannot eliminate
opaque shared-host scheduling, load or frequency variation. The
environment was Linux 6.18.64 x86-64, Python 3.12.16, AMD EPYC 9V74
with nine visible CPUs and 10,206,448 KiB total memory. No cgroup
directory was available. Both builds were measured in four alternating
baseline-first/candidate-first paired rounds using fresh child
processes and a lightweight launcher. The first validation runs and
normal page-cache warming happened before measured rounds; this is
not a cold-host or cleared-filesystem-cache benchmark.

Each build completed 160 unsampled plans: 64 public serial, 64
public four-way, 16 large serial and 16 large four-way. All limits
(65,536 KiB individual RSS, 196,608 KiB sum of four individual peaks
and 5,000 ms child wall time) passed. CPU is wait4 user plus system
time. The sum of individual high-water RSS is not a simultaneous
memory measurement. Throughput uses completed plans/updates divided
by observed batch span, not the sum of overlapping child latencies.

| Unsampled workload | Baseline → Candidate median child ms | Baseline → Candidate p95 child ms | Baseline → Candidate throughput | Baseline → Candidate total child CPU s | Peak child RSS KiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| Public serial | 6.656 → 5.556 | 23.701 → 30.926 | 108.08 → 117.26 plans/s | 0.551 → 0.524 | 12,288 → 12,288 |
| Public four-way | 7.032 → 8.835 | 25.377 → 24.730 | 282.45 → 281.86 plans/s | 0.546 → 0.559 | 12,800 → 12,800 |
| Large serial | 66.628 → 59.070 | 135.711 → 108.141 | 55,998 → 59,396 updates/s | 1.128 → 1.066 | 12,560 → 12,528 |
| Large four-way | 84.393 → 127.629 | 330.953 → 397.449 | 107,827 → 83,103 updates/s | 1.654 → 2.247 | 12,800 → 12,800 |

The maximum four-child sum of individual RSS peaks was 51,200 KiB
for both concurrent workload families and builds. Linux wait4 block
input/output operation counts were zero in all phases; this does not
establish zero logical I/O or cold-storage behavior. Each baseline
and candidate measurement matched the same snapshot and report byte
counts (for example, large four-way 3,873,120 and 26,908,420 total
bytes respectively). The small launcher's no-op child peak was
9,728–9,856 KiB, recorded separately and never subtracted.

### Separate sampled memory observation

Two additional alternating four-way runs of the large fixtures per
build sampled the actual live planner children via Linux
`smaps_rollup`. Aggregate peaks require a complete four-live-child
sweep. The observed memory-time integral uses the trapezoid between
adjacent valid samples of the same child only; missing intervals and
unobserved start/exit lifetimes are excluded, not extrapolated. The
timings above are from the separate unsampled phase.

| Sampled four-way large observation | Baseline | Candidate |
| --- | ---: | ---: |
| Complete four-child sweeps | 15 | 30 |
| All valid per-child samples | 143 | 146 |
| Observed child seconds (aggregate) | 0.655640 | 0.588619 |
| Maximum adjacent sample gap ms | 26.110 | 12.636 |
| Observed average per-child RSS KiB | 10,414 | 10,151 |
| Observed average per-child PSS KiB | 5,636 | 5,517 |
| Sampled simultaneous peak sum RSS KiB | 44,456 | 46,736 |
| Sampled simultaneous peak sum PSS KiB | 22,597 | 24,597 |
| Observed RSS GiB-seconds | 0.006512 | 0.005698 |
| Observed PSS GiB-seconds | 0.003524 | 0.003097 |

The observed intervals and sample gaps differ, so these memory-time
values are partial sampled integrals, not a comparative full-lifetime
GiB-second or production-service resource-cost claim. Neither
cgroup-wide memory nor worker subprocess memory is established here.

### Large four-way regression remains open

The first measured round already showed the same direction:
large four-way median 56.999→68.023 ms, throughput 63.11→50.07
plans/s and total CPU 0.201→0.266 s. Across all four paired rounds,
the candidate's large-four median increased 51.23%, throughput fell
22.93%, and CPU rose 35.87%, despite improved large serial latency.
Public four-way aggregate throughput was essentially unchanged.
This is an observed regression to investigate, not a performance
completion claim. Tail variation on the shared host was substantial.

Between the two production revisions, the ordinary planner's relevant
source differences are in `src/planner.rs` and
`src/planner/versioning.rs`: new `same-major` validation/selection branches
and a separate omitted-npm-strategy projection option. In these
existing `plan` fixtures those optional behaviors should be inactive.
The additional branches and changed compiled code/layout might affect
ordinary hot paths, but no specific cause has been established.
The other major changes concern optional lifecycle/SCM/lockfile
operations not invoked by the measured offline plan command.
The executable grew from 14,173,248 to 14,362,080 bytes; this alone
does not explain the observed difference.

The next focused retest uses the identical four audited large cases,
eight alternating A/B and B/A rounds and a per-case/raw per-round
report with separate user and system CPU accounting. It must retain
the same artifact and fixture digests, omit the memory sampler from
timing, and investigate concentration or environmental noise rather
than dropping an unfavorable case.

### Focused repeat of the large four-way comparison

After the first contention signal, a second coordinated quiet slot
(14:01:02–14:01:06 UTC) reran the same four audited large workloads,
same two executable SHA-256 pins and exact report bytes. No memory
sampler was active. Eight balanced pairs alternated the starting
build; each build completed 32 plans with independent wait4 user and
system CPU accounting:

```sh
python3 -B scripts/paired_planner_performance.py "$PUBLIC_SHADOW" \\
  --baseline "$BASE" --candidate "$CANDIDATE" \\
  --baseline-digest "$BASE_SHA256" --candidate-digest "$CANDIDATE_SHA256" \\
  --rounds 8 --focus-large-four
```

| Focused large four-way | Baseline | Candidate |
| --- | ---: | ---: |
| Aggregate plans/s | 44.826 | 46.999 |
| Aggregate updates/s | 183,607 | 192,509 |
| Median full batch ms | 78.123 | 84.420 |
| Median / p95 child ms | 63.888 / 151.462 | 72.742 / 100.052 |
| Total child CPU s | 2.160424 | 2.089472 |
| User / system CPU s | 1.709759 / 0.450665 | 1.680939 / 0.408533 |
| Peak individual RSS / sum of individual peaks KiB | 12,800 / 51,200 | 12,800 / 51,200 |
| Maximum no-op launcher RSS KiB | 9,856 | 9,856 |
| Input/output block operations | 0 / 0 | 0 / 0 |

| Round | First build | Baseline batch ms | Candidate batch ms | Baseline CPU s | Candidate CPU s |
| --- | --- | ---: | ---: | ---: | ---: |
| 1 | Baseline | 113.38 | 86.31 | 0.365 | 0.281 |
| 2 | Candidate | 70.82 | 77.33 | 0.216 | 0.218 |
| 3 | Baseline | 82.77 | 82.53 | 0.248 | 0.278 |
| 4 | Candidate | 77.21 | 102.50 | 0.244 | 0.310 |
| 5 | Baseline | 52.87 | 88.27 | 0.181 | 0.287 |
| 6 | Candidate | 59.59 | 77.38 | 0.192 | 0.239 |
| 7 | Baseline | 79.03 | 53.35 | 0.233 | 0.186 |
| 8 | Candidate | 178.20 | 113.19 | 0.481 | 0.292 |

Each build won four batch comparisons. In the baseline-first subset,
the cumulative batch time was 328.053→310.462 ms; in the
candidate-first subset, 385.820→370.398 ms. The previous 22.93%
aggregate throughput regression and 35.87% total CPU increase did
not reproduce in this focused aggregate: throughput improved 4.85%
and CPU decreased 3.28%. However median batch and child latencies
still increased, and the aggregate throughput improvement reflects
substantial tail variability. These outcomes must not be summarized
as a proven universal speedup or closure of the P15 gate.

| Concurrent case | Median child ms before → after | Total CPU s before → after | User CPU s before → after | System CPU s before → after |
| --- | ---: | ---: | ---: | ---: |
| Sparse npm | 71.005 → 79.105 | 0.556046 → 0.569908 | 0.425120 → 0.466871 | 0.130926 → 0.103037 |
| Dense npm | 49.820 → 56.518 | 0.426033 → 0.403033 | 0.334301 → 0.296175 | 0.091732 → 0.106858 |
| Mixed colocated | 72.558 → 74.936 | 0.621994 → 0.518301 | 0.523972 → 0.446291 | 0.098022 → 0.072010 |
| Mixed separated | 60.768 → 77.967 | 0.556351 → 0.598230 | 0.426366 → 0.471602 | 0.129985 → 0.126628 |

The remaining candidate for investigation is particularly the separated
mixed-manager case: total user CPU was 10.61% higher, with six of
eight paired observations higher and a median paired increment of
10.325 ms user CPU (9.968 ms wall time). This finite sample does
not establish causality or significance. Dense and colocated mixed
total CPU decreased, and sparse npm user CPU increased while system
CPU decreased. A uniform planner slowdown therefore is not
established.

The ordinary planner changes described above are guarded by
`same_major` or `default_npm_auto`, both inactive for this fixed
legacy `plan` configuration. New per-dependency conditionals and
enum/code layout remain a plausible source of instruction/cache
effects, but host scheduling, CPU frequency and mixed-job overlap
are also plausible. This host did not provide a `perf` executable
for a hardware-cycle or instruction-count comparison. A useful
next isolation test is the exact separated mixed workload alone
in fresh serial and four-identical-child batches, with the same
balanced ordering, followed by profiling/fast-path changes only
if the residual user-CPU regression reproduces.

Raw captured metrics are retained as
[initial paired run](benchmark-evidence/b5a8606-1778052-paired.json)
and [focused large four-way run](benchmark-evidence/b5a8606-1778052-large-four-focus.json).
The focused artifact includes every round's order, batch span,
per-case child wall time, user/system CPU, peak RSS, output digest
and block operation counts. Both artifacts include only fixture
and report hashes and numerical benchmark measurements, not
repository contents.

The two opt-in memory integrations have different denominators. The
whole-live-set `observe_usage` samples a verified common process set;
`observe_integral` accumulates each child's adjacent complete
observations and reports observed child-seconds. Neither reports an
unobserved lifetime as zero resident memory. The per-child integration
now also excludes scheduling gaps over 50 ms, preserving the largest
observed gap as a diagnostic and using the next valid sample as a new
anchor. The two previous measured maximum gaps were below that bound,
so the preserved raw measurements are unchanged. Do not substitute
observed child time for elapsed batch duration or actual instrumented
memory occupation when their sample coverage differs.

### Isolated separated mixed-manager follow-up

A third coordinated quiet window (14:09:14–14:09:26 UTC) isolated the
remaining suspect workload. The earlier mixed-separated snapshot
SHA-256 `d78d47a09d0151371b5c8e122b9be3a3161374ef6398a81f6f80dd46840809c8`
and report SHA-256
`017d22ae9b3fdaa7efe780f577dde212e212ca53388ecd81b7ce273b88a67896`
were independently supplied and revalidated against both unchanged
native executable pins. Each fresh serial run and four-identical-
children batch consumed those exact 4,096-update snapshot bytes.
Twelve paired rounds balanced both build order (AB/BA) and phase
order (serial/four-way); all four combinations occurred three times.
This was entirely unsampled timing/CPU accounting, not the
PSS-sampling phase.

```sh
python3 -B scripts/paired_planner_performance.py "$PUBLIC_SHADOW" \\
  --baseline "$BASE" --candidate "$CANDIDATE" \\
  --baseline-digest "$BASE_SHA256" --candidate-digest "$CANDIDATE_SHA256" \\
  --rounds 12 --focus-separated \\
  --focus-input-digest "$PREVIOUS_MIXED_SEPARATED_INPUT_SHA256" \\
  --focus-report-digest "$PREVIOUS_MIXED_SEPARATED_REPORT_SHA256"
```

| Observation | Serial baseline → candidate | Four identical baseline → candidate |
| --- | ---: | ---: |
| Verified native plans per build | 12 → 12 | 48 → 48 |
| Aggregate updates/s | 49,332 → 60,687 | 90,825 → 114,130 |
| Median child wall ms | 72.305 → 65.787 | 126.940 → 99.424 |
| p95 child wall ms | 172.056 → 96.786 | 388.649 → 197.587 |
| Total child CPU s | 0.956288 → 0.777106 | 6.773886 → 5.453216 |
| User CPU s | 0.728149 → 0.664728 | 5.418348 → 4.191778 |
| System CPU s | 0.228139 → 0.112378 | 1.355538 → 1.261438 |
| Peak individual RSS KiB | 12,288 → 12,288 | 12,800 → 12,800 |
| Sum individual peaks KiB, maximum | 12,288 → 12,288 | 51,200 → 51,200 |
| Wait4 input/output block operations | 0/0 → 0/0 | 0/0 → 0/0 |

All four build/phase-order strata improved aggregate four-child
throughput, while individual paired batch wins were evenly split
(6/12) and the candidate had lower total batch CPU in 5/12 pairs.
The median paired four-child CPU difference was +27.433 ms despite
the candidate's improved aggregate CPU; two of the four stratum
CPU totals increased slightly and two decreased. Serial latency
was lower in 8/12 pairs and CPU in 9/12, with median paired CPU
difference -8.127 ms. The four-case composition and the shared-host
tails therefore matter; aggregate improvements alone do not establish
a stable universal performance increase.

The earlier mixed-separated user-CPU increase in the heterogeneous
batch did not reproduce as an aggregate isolated-workload regression.
The isolated candidate's aggregate serial/four throughput was
23.02%/25.66% greater and aggregate CPU 18.74%/19.50% lower. Combined
with the earlier balanced mixed-batch retest, this is evidence against
a stable concentrated slowdown from the newly guarded legacy-planner
branches on these frozen inputs. It is not proof that those branches
can never slow another workload. A code optimization that risks
compatibility should not be attributed to a causal regression that
the controlled isolate did not establish. The general current/final
revision performance gate, other workloads, cgroup-wide cost and
production performance remain separate.

[The raw isolated run](benchmark-evidence/b5a8606-1778052-mixed-separated-focus.json)
records both balancing dimensions, all per-round/child metrics and
exact input/report/build pins, alongside the initial and focused
heterogeneous-run files linked above.

### Exact second-to-fifth continuation quiet comparison

Two separately preserved optimized Linux x86-64 builds were measured
on the same quiet nine-affinity AMD EPYC host (kernel 6.18.64; Python
3.12.16), with all cooperating build and reference workers paused.
The baseline source `177805206f4c9b088996e841ef131ea7fb9c8d9ab115a99d8ab120df5fde4cac`
and candidate source `44435f8eee7ed65c37cb8a923cd89e4f82ae4ab888601b672209d3f6e7926d74`
were fixed official release/profile/linker builds. Native SHA-256:
`ab12d8336c02486d3b7168bc71f252793e46b296c0a4442836e9022d1e8e767e`
(14,362,080 bytes) and
`9bda08bd7f724722353dd4a6b8f8ae9051863b5a6e45cec7bdfd8ad55597f81f`
(15,760,560 bytes). The paired driver and 50 ms-capped sampled-memory
helper were taken unchanged from the corrected wave-five driver source
`f11abd5171eadecec427ae36c10feda6f1263ed2b6585b33f443a55531f854a0`
(SHA-256 `fe05ece83b8f97d164e08560289061faf14e3f201209c615d67d936af632326e`
and `77cc260f0cc7e5b6a6b00052b2245a6df45c1468e292fa20f2e51579686ea697`;
launcher `aba7585f571a6a5aa35f613ee8ffe74908188a8d2bbf4b9b0381f15dc9e328d9`).
The same 16 pinned public pairs (inventory
`1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be`)
and four 4,096-update synthetic plans were audited before measurement.
Every report byte was equal across both builds and every repeated sample;
public reference differences, warnings and over-budget results were zero.
Four AB/BA rounds plus two separately sampled four-way rounds took 27
seconds and exited successfully. The raw validated result is
[1778052-44435f8-paired.json](benchmark-evidence/1778052-44435f8-paired.json),
SHA-256 `95bd2d388d14dd9cfb821fdaa52379e1d95ec30d31a0cffc9e927b617acdb437`.
The broad measurement deliberately records phase aggregates, not per-case
raw timing; use the follow-up focused driver to attribute any regression.

| Offline phase | Plans per build | Throughput plans/s before → after | Median latency ms | p95 latency ms | Total child CPU s | Peak individual RSS KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Public serial | 64 | 124.91 → 126.79 | 6.209 → 5.322 | 15.025 → 13.207 | 0.489 → 0.478 | 12,288 → 12,288 |
| Public four | 64 | 299.59 → 325.98 | 6.964 → 7.313 | 18.965 → 22.277 | 0.480 → 0.493 | 12,800 → 12,800 |
| Large serial | 16 | 17.399 → 18.433 | 55.690 → 55.033 | 126.946 → 125.126 | 0.890 → 0.846 | 12,288 → 13,100 |
| Large four | 16 | 38.342 → 29.874 | 78.185 → 80.531 | 140.986 → 253.372 | 1.228 → 1.508 | 12,800 → 13,036 |

All measured block input/output operations were zero; the fixture and
report byte counts stayed exactly equal. The four large fixtures are
sparse (4,096 npm manifests), dense (4,096 unique npm dependencies in
one manifest), mixed-colocated and mixed-separated (1,024 each npm,
Bundler, Cargo and Docker, with shared or separated workspace parents),
using the ordinary `plan` command, not newly projected ecosystem
versioning defaults. Exact input and report pins and first round are
retained in the raw result, including mixed-separated input
`d78d47a09d0151371b5c8e122b9be3a3161374ef6398a81f6f80dd46840809c8`
and report `017d22ae9b3fdaa7efe780f577dde212e212ca53388ecd81b7ce273b88a67896`.

The large-four aggregate again shows an important observed penalty:
throughput −22.09%, CPU +22.83%, p95 +79.71%. However the first measured
four-way batch dominates this result: throughput 42.12 → 15.68 plans/s
and CPU 0.305492 → 0.655624 s (user 0.193669 → 0.493879, system 0.111823 →
0.161745). The other three batches, as derivable from the retained
aggregate and first-batch measurements, instead show throughput
37.230 → 42.796 plans/s (+14.95%) and total CPU 0.922252 → 0.852357 s
(−7.58%; user 0.717598 → 0.670009, system 0.204654 → 0.182348). Do not
exclude the first sample or attribute it to a proven cause. It may
reflect host scheduling or changed code/layout; a focused balanced
per-case repeat of eight or more rounds must investigate it before
claiming a sustained hot regression or improvement.

Separate memory observations covered two four-way rounds per build,
with 112 → 107 valid child samples, 20 → 19 complete four-worker sweeps,
and maximum observed sample gap 12.783 → 12.729 ms, under the 50 ms cap.
Observed child time was 0.468099 → 0.495981 s; summed sampled RSS area
0.00428574 → 0.00526362 GiB-seconds (+22.82%) and PSS area
0.00229207 → 0.00270773 (+18.13%). Mean sampled child RSS 9,600 → 11,128
KiB, PSS 5,134 → 5,725 KiB; sampled full-width peak RSS 45,688 → 50,400
KiB and PSS 23,893 → 25,324 KiB. These are separately sampled estimates
of the observed child interval, not integrated full process lifetimes,
production cgroup cost or simultaneous physical allocations. No AC-15
closure follows merely from these observations.

### Exact snapshot-local Cargo and NuGet guard memo optimization

In the same coordinated quiet slot the two exact same-source candidates
were compared: pre-memo source
`af3f98c03fb551970624f0c57b574c5764353531e9021ea7512babc231501ed4`
versus post-memo source
`f81676ba8b53bce4eb5e751636441ee5020374fbff19755379338e7235b95783`.
The before/after build used the same checkout path, official Rust
1.101.0, mold/linker/profile/path-remapping flags; the only source
changes are `src/planner.rs` and `src/planner/unlocked_scopes.rs`.
The latter memoizes only successful exact-path guard checks bound to one
immutable snapshot and maintains all original lock/ownership/manifest
holds. Native SHA-256 before
`55ca798a73c7ea8bf7167b93fd628a251d7e02722e34b38ee5b29a28f54cac67`,
after `ab5962d2c5df9e493a2f6a28273d93733b9c79644cd95bf9fc914f4a110eeca9`.

[The paired driver](../scripts/literal_guard_performance.py) SHA-256
`4f520575bcfb15ddedbd09a57ecc2fa332bf3be6ae7ca48317f63885ae34b1db`
used five independent offline input cases of 512 declarations each,
0 or 2,048 unrelated files and one or 32 NuGet projects. Each accepted
case was checked for its independently expected dependency and output
coverage, then every native output report was byte-identical before
and after in all four balanced AB/BA rounds. The six separate Cargo
nested/lock/workspace and NuGet ordinary/named lock/ancestor-props
controls continued to exit 1, with zero stdout and identical generic
public stderr SHA-256 `2f39bea2683e68f9e6f9b3ed0dd8bf083a1499b2528b66125209ce037e7dc32d`.
The unrelated locked project in the NuGet cases had no declarations and
did not spuriously block a different exact project. Input identities and
raw per-round wait4 user/system/peak RSS/report bytes are retained in
[af3f98-f81676-memo-paired.json](benchmark-evidence/af3f98-f81676-memo-paired.json),
SHA-256 `64b2598a36d1d8f065a005982b0e44920f617cc71ea3f072dadaf8e9e165c0f4`.
The complete second comparison took 13 seconds, exit zero; host
one-minute load was 1.63 just before both measurements and 1.43 after.

| Synthetic `plan-evidence` case | Input → report bytes, equal | Median ms before → after | p95* ms before → after | Plans/s before → after | Total child CPU s before → after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Cargo dense root | 33,396 → 147,332 | 439.47 → 238.44 (1.84×) | 519.72 → 295.27 | 2.21 → 3.98 | 1.7602 → 0.9689 |
| Cargo dense + noise | 135,796 → 147,332 | 456.84 → 240.76 (1.90×) | 474.68 → 254.45 | 2.24 → 4.24 | 1.7832 → 0.9413 |
| Cargo compatible + noise (no edit) | 131,700 → 153 | 243.95 → 6.23 (39.14×) | 294.26 → 7.78 | 4.12 → 156.47 | 0.9419 → 0.0246 |
| NuGet dense + noise | 153,936 → 153 | 49.54 → 6.87 (7.21×) | 77.32 → 8.84 | 19.11 → 148.53 | 0.2083 → 0.0261 |
| NuGet 32 projects + noise | 156,988 → 153 | 35.83 → 9.22 (3.88×) | 75.30 → 12.35 | 22.36 → 103.19 | 0.1779 → 0.0350 |

\* The nearest-rank p95 with four samples is the maximum, not a reliable
long-tail population estimate. Peak individual RSS was 12,288 KiB for
all five cases on both builds, with a separately measured no-op launch
footprint around 9,728–9,856 KiB and no block I/O operations. No PSS area
or cgroup cost was measured in this memo-only comparison. The compatible
Cargo row has no update preflight and intentionally isolates repeated
TOML/companion guard work; major edits retain their other verification
cost. Likewise the bare NuGet lower bound requires no manifest effect,
so it exposes the original repeated scope inspection. The improvement is
reproducible in every paired sample of these targeted cases, not evidence
of that speedup in every ecosystem or a whole-service benchmark. The
independent memo equivalence proof ([SMT ledger](../verification/README.md#immutable-snapshot-literal-guard-memo-equivalence))
assumes exact deterministic uncached guards and an immutable snapshot;
this native comparison supplies the separate actual report/denial
replay. Exact current-vs-upstream, long-tail and real cgroup/contention
coverage remain separate AC-15 requirements.

### Focused twelve-round exact wave2-to-wave5 large-four follow-up

The earlier wave2-to-wave5 broad aggregate's first-batch outlier was
followed by a separate five-second coordinated quiet, unsampled,
12-round AB/BA experiment. The two fixed executable digests, four
input/report pins, release flags, native launcher and ordinary planner
command were identical to the broad observation; the per-case driver
recorded all 48 native child observations on each side and the order
and wall span of every four-way batch. All report bytes matched, with
zero block input/output operations. No cooperating worker was running
CPU-heavy work during this short experiment (one-minute load 1.59 at
start, 1.55 at finish; Python 3.12.16). Raw complete measurements:
[1778052-44435f8-focused-large-four.json](benchmark-evidence/1778052-44435f8-focused-large-four.json),
SHA-256 `18aee67b57691dfde9c138c881a48a8226f31bb5b37c8499f1f5dc9d0408f737`.

The aggregate throughput was 49.824 → 46.838 plans/s (−5.99%), with
p50 61.848 → 65.599 ms (+6.06%), p95 114.924 → 134.594 ms (+17.12%),
CPU 3.098200 → 3.168553 seconds (+2.27%; user 2.419925 → 2.535979,
system 0.678275 → 0.632574), peak individual RSS 12,800 → 13,004 KiB.
The broad −22.09% throughput/large CPU penalty and the previous extreme
first-batch magnitude were not reproduced in this focused aggregate;
there is still a smaller order-sensitive latency/CPU difference, not
proof of universal speedup or a specific source-level regression.

| Large case (12 per build) | Median latency ms | p95* latency ms | CPU s | User CPU s | System CPU s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Dense npm | 53.779 → 53.673 | 104.003 → 97.754 | 0.657245 → 0.652121 | 0.450323 → 0.480568 | 0.206922 → 0.171553 |
| Mixed-colocated | 64.793 → 70.481 | 150.255 → 166.930 | 0.853609 → 0.931118 | 0.664681 → 0.754175 | 0.188928 → 0.176943 |
| Mixed-separated | 65.926 → 63.553 | 153.292 → 159.274 | 0.841790 → 0.795753 | 0.702413 → 0.659841 | 0.139377 → 0.135912 |
| Sparse npm | 58.289 → 63.311 | 114.924 → 134.594 | 0.745556 → 0.789561 | 0.602508 → 0.641395 | 0.143048 → 0.148166 |

\* Nearest-rank p95 at 12 samples is the largest observation. The
mixed-colocated candidate had more CPU in eight of 12 pairs and a
median paired wall ratio 1.190; sparse CPU increased in seven of 12,
wall ratio 1.063. Dense was nearly neutral and mixed-separated total CPU
fell 5.47%. The order split is important: across the six baseline-first
pairs, baseline/candidate batch spans were 0.528460/0.610363 seconds
(+15.5% candidate), CPU 1.676357/1.794645; across the six candidate-first
pairs, spans 0.434932/0.414456 seconds (−4.7% candidate), CPU
1.421843/1.373908. This does not justify discarding either order or a
cold-like outlier; it shows the importance of repetition and the
remaining host-order confound. A homogeneous mixed-colocated or sparse
repeat may help locate a real ordinary planner hot path. No memory
area was sampled during this focused timing experiment, and neither
fixture family is a whole production workload.

### Distinguish a true pinned-upstream performance lane from native public budgets

The last `public_replay.py` stage, `public_performance.py`, prepares
synthetic release probes from the native extraction, then measures the
native planner against its absolute limits. Its matched option can
compare two native builds using identical frozen snapshot/report bytes.
It does **not** time an original Renovate runtime. Similarly, the public
shadow inputs bind independently captured reference answers, not
reference processor timings. Neither is a true upstream performance
ratio.

The existing [`group_benchmark.py`](../scripts/group_benchmark.py) is a
narrower true upstream measurement: both workers consume the same fixed
small or dense synthetic npm fixture, and each request must produce the
same independently captured normalized grouping and warning multisets.
The actual pinned Renovate worker imports its extraction, configuration,
normalization, and `branchifyUpgrades` modules; the native worker also
runs its ordinary planner with the one fixed available minor version.
The fixture intentionally supplies the upstream synthetic upgrade rather
than exercising network release lookup. This is the reviewed offline
grouping response scope, not entire dependency update operation.

For example the actual wave-five [Reference #81 compare
job](https://github.com/mkusaka/renovo/actions/runs/52991665845/job/164075517769)
reported the following fixed grouping observations despite its distinct
Maven fixture failure (the repaired Reference #82 later passed):

| Fixture and worker | Live peak RSS KiB | Startup ms | First request ms | Warm median ms |
| --- | ---: | ---: | ---: | ---: |
| Small Renovo (21 requests) | 6,404 | 1.301 | 0.664 | 0.127 |
| Small Renovate (21 requests) | 464,076 | 2,018.783 | 67.002 | 22.003 |
| Dense Renovo (5 requests) | 7,076 | 1.349 | 1.552 | 0.738 |
| Dense Renovate (5 requests) | 752,628 | 2,024.028 | 870.329 | 781.955 |

The observed peak ratios were 1.38% and 0.94%, under the existing
65,536 KiB and 25%-of-upstream gates. These are actual original-runtime
measurements for one synthetic scope, not the native public plan stage.

The independent [`group_cost_benchmark.py`](../scripts/group_cost_benchmark.py)
extends that same input/response scope without changing the existing
mandatory gate. It pins both executable files and the verified reference
archive, rotates whole-worker startup/request runs AB/BA, audits every
response and keeps the exact fixture and normalized output digests. It
records cold startup, first request and combined readiness-plus-first,
warm request p50/p95 and throughput, process `wait4` user/system time,
live `VmHWM`, separate warm/first process tick deltas, and block I/O. The
Linux tick deltas are coarse for tiny individual requests; aggregate
phase deltas and full process CPU are distinct. Separate sampled rounds
bind `/proc` memory measurements to the worker's PID and process start
identity, and report RSS/PSS GiB-seconds over observed intervals only
with a maximum 50 ms integration gap. A short phase with no valid
intervals is unobserved, not zero cost. The task count and all
other cooperating work must be controlled separately from the sampled
rounds. The unchanged live worker RSS ceilings/ratio remain enforced on
each paired run. In addition the no-op launch footprint is recorded;
wait4 peaks are not blindly substituted for live worker HWM.

The fixed native wave-six grouping helper SHA-256 is
`28dbdaa6ed8beabc72458d529909efb79823230d0d8a65bab883e9c0f7b3d881`,
and the fixed Node 24.22.3 executable SHA-256 is
`a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01`.
At the initial design checkpoint the optional driver (SHA-256
`e0e8cd0b84c318df46bc01dc47d70333f9dce2d34e8d02930b55ff89b6e7faeb`)
had passed five static/synthetic worker tests without an actual
upstream timing result. The updated driver below
(`d9793135c7ac296fdd2fa3dfb7b42dabc9017764882d7843034c5001f5cd0c51`)
adds incremental exact checkpoints and separate preflight; actual small
and dense runs are recorded later in this document. Synthetic test
values are never treated as measured Renovo/Renovate costs.
Use a separate quiet slot for each fixture if needed, retaining balanced
whole-worker order and identifiable request/sample counts. The existing
upstream archive/source verification and process-local offline fixture
restrictions must be retained.

A second lane should compare the explicit **same public artifact task**,
not native plan-only against all upstream work. The 16 fixed public npm
snapshots already bind identical package manifest/lock bytes, synthetic
catalog, `auto`/`bump` range policy and single combined group. For each
case, use the actual pinned modules in `public_npm_oracle.PROBE` for
extraction, lock parsing, normalized dependency identity, range/current
resolution, release filtering, bucket selection, generated candidate and
`updateDependency` manifest edit. Separate the selected one-case mode
from the existing batched four-mode capture. On the native side execute
the corresponding explicit extract/plan and (when a group exists) patch
until both implementations produce the exact same dependency roster,
normalized selected changes and final manifest byte SHA-256; unchanged
cases retain the original manifest. Explicitly account for native CLI's
separate process and possible repeated planning versus one original
runtime command. Use frozen inputs, locally mocked data, no network/SCM
or real registry, audited outputs and separate timing/memory phases.
Cold operator-task latency and resource cost are comparable; a warm
in-process comparison needs a matching native persistent task helper
and independently controlled per-request state rather than assuming
fresh CLI launches equivalent to a warm Node process. This public task
lane remains a planned comparison; no result is attributed to it until
those direct matched measurements are made.

#### Separate preflight and interrupted-pair checkpoints

An initial isolated small-lane attempt at this scope on 2026-12-31
used four alternating unsampled pairs and two independently sampled
pairs (20/80 warm requests); the outside 29-second deadline returned
**exit 124**, before a final report was produced. There was no usable
raw output from that attempt, no completed-pair claim, and the dense
lane was not started. Do not turn this into a performance result or
an oracle mismatch. Instead, preserve completed exact pairs separately
from the terminal result and allocate a generous outside deadline per
lane, retaining the same balanced rounds and warm/request semantics.

`group_cost_benchmark.py --preflight-only --fixture both` separately
verified the pinned source, native helper SHA-256 and Node executable
SHA-256, fixed 581/12,907 byte snapshots, normalized expected reports
and source worker inputs: [raw non-timed preflight](benchmark-evidence/wave6-group-cost-preflight.json),
SHA-256 `3875721e4b4e7c49d3ed747c337fd24748aab74f79ca7b7370a89617e207674e`.
The preparation integrity check took 1.271 s in ordinary shared work
and ran no worker; it is not startup, warm latency or a measured speed
comparison. The actual command always repeats the same fixed checks
before running workers and after all pairs, regardless of preflight.

Use a fresh `--checkpoint /private/path/case.jsonl` in each actual
measurement. The exclusive JSONL contains input identity, before/after
verification durations, case identities, pair order and warm count,
only individually complete and fully checked paired raw samples,
and finally an explicit whole-run completion marker. A started pair
without a completed record does not contribute data, and a partial
checkpoint never becomes a full comparison. Appending each completed
pair occurs outside worker lifetimes. Unit/fake-worker checkpoint,
phase coverage, IPC, latency, process identity, gated memory and
negative output checks: **6/6 passed**. Actual balanced upstream
performance is still pending the next quiet slot.

#### Real pinned public npm cold equivalent operator task (prepared)

A separate `scripts/public_npm_operator_cost.py` compares one exact
public manifest/lock input and one reviewed mode/catalog at a time.
It specializes only the two fixture loops in the existing pinned
`public_npm_oracle.PROBE` (mode `auto` or `bump`, installed-only or
floor-and-installed), so the actual Renovate manager extraction,
lock parsing, name normalization, range strategy, current/filter,
bucket, generate and edit implementations remain in place. Node's
single cold invocation must return the exact declaration identities
(including original section/current/locked values) and update edits;
Renovo uses its actual cold `extract`, `plan`, and conditional
manifest-only `patch combined` commands. Both must produce identical
canonical declarations, changes and final manifest-byte SHA-256,
and every repetition must repeat that same normalized digest. Any
unexpected diagnostic/extra patch file is a failure, not a timing result.
The source input digest and native snapshot/catalog digest are fixed per
case. Input construction and archive/executable validation are outside
worker timing and repeated before/after the actual run. The operator
wall includes all process invocations, output transport and result
normalization for the requested task; there is no comparison of native
plan-only against a full Node task. Renovo's intermediate CLI launches
are deliberately included; architecture is part of this cold task.

Each case uses an equal number of independently cold AB/BA pairs;
separate sampled pairs collect actual child resource usage and
resident/PSS GiB-seconds only for wholly observed per-child intervals.
CPU totals sum reaped children's user/system times; peak RSS is the
largest sequential child's high-water mark, **not** a sum. Unobserved
very short native lifetimes remain unknown, not zero. Throughput is
serial cold tasks per second, not concurrent or steady-state/warm
throughput. This scope executes neither project code nor package
installation, actual remote registry/SCM, lock regeneration, repository
writes, nor arbitrary Renovate config.

Non-timed preflight against fixed f9ee Renovate, exact Node24.22.3 and
wave6 release executable `ab5962d2c5df9e493a2f6a28273d93733b9c79644cd95bf9fc914f4a110eeca9`
verified all **16** (four public manifests/locks with 6,17,6,13
reviewed declarations, four mode/catalog cases each), exact source probe,
input and catalog digests. [Raw preflight](benchmark-evidence/wave6-npm-operator-preflight.json)
SHA-256 `6ebc88283e1549085d9b4c19d73474c3b47531890dffd10950941d32f391f7fb`;
setup 0.744 s, no real worker was run. The five direct/fake-worker
unit controls passed. This is prepared comparable scope, not an actual
upstream/native speed/cost result. Run with `--project` to split honest
quiet slots while retaining balanced pairs and unique checkpoints.

#### Actual paired pinned upstream small grouping worker, sixth continuation

The isolated retry completed **exit 0, 61 s** on 2026-12-31, with
before/after source and executable verification, all four unsampled
AB/BA worker pairs (20 warm requests each) and both independently
sampled AB/BA pairs (80 warm requests each). Every ready/first/warm
response on each side matched the same exact independently normalized
581-byte snapshot. The original per-pair live-HWM requirements (native
<=65,536 KiB and <=25% of upstream) were preserved and passed. The
original 29-second attempt remains a separate timeout without results.
The real dense worker comparison is still pending, as are actual
cold public operator comparisons; the figures below are not arbitrary
end-to-end Renovate or production throughput.

Pinned upstream revision `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`,
Node exact SHA-256 `a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01`,
wave6 optimized grouping helper
`28dbdaa6ed8beabc72458d529909efb79823230d0d8a65bab883e9c0f7b3d881`,
raw snapshot `423288f635640b4ff99387c7b8bd9f78d743fea4a3ff040aff0a7b1c5bf05e5b`,
normalized expected report `dbdfe41319e72682d50a9ab706cb6990eb9b8a7531b77f99ee0c05c8570870df`,
source worker `65c08b337dfa596c0d0f8f2dc1b5410c1f93b8858810c9374e0fe2abd9f2254f`.
The paired fixture consumed the real prepared pinned manager/grouping
source; no registry, package installation, SCM or remote write path.
Other local Rust/Node jobs confirmed stopped for the dedicated slot;
this is still one shared-host observation, not a portable hardware
claim. Before/after integrity checks took 0.523/0.700 s outside worker
phases.

| Unsampled exact same scope | Pinned Renovate | Renovo |
|---|---:|---:|
| Startup p50 / p95 (ms, 4 each) | 5,974.991 / 7,645.093 | 3.156 / 5.046 |
| First request p50 / p95 (ms, 4 each) | 116.389 / 169.199 | 1.487 / 2.286 |
| Cold startup + first p50 / p95 (ms, 4 each) | 6,117.549 / 7,731.460 | 4.643 / 7.332 |
| Warm p50 / p95 (ms, 80 each) | 47.063 / 116.734 | 0.185 / 0.497 |
| Warm serial throughput (requests/s) | 15.343 | 4,181.355 |
| All four reaped workers user / system CPU (s) | 33.682434 / 6.861045 | 0.021566 / 0.010726 |
| Maximum live worker HWM (KiB) | 466,304 | 5,484 |
| Maximum wait4 HWM (KiB) | 466,304 | 25,128 |

Warm throughput is measured over the actual request-response times,
not startup, concurrency or wall-clock service capacity. The 1.176%
live-HWM ratio is the observed original memory gate, whereas the native
wait4 value equals the independently observed 25,128 KiB no-op child
launch floor; no subtraction of RSS maxima or false child-only peak is
used. The 100 Hz `/proc` clock reported zero warm-phase CPU tick delta
for the short unsampled native workers; do not interpret this as no
CPU work. Reaped whole worker usage above is the more informative
high-resolution CPU measure and includes process initialization.

| Independently sampled 2×80 scope | Pinned Renovate | Renovo |
|---|---:|---:|
| Warm p50 / p95 (ms, 160 each) | 51.787 / 130.606 | 0.180 / 0.503 |
| Whole worker user+system CPU (s) | 33.857513 | 0.040817 |
| Whole-worker sampled peak RSS/PSS (KiB) | 530,436 / 529,313 | 5,348 / 4,745 |
| Whole-worker valid observed intervals | 1,866 | 28 |
| Whole-worker observed duration (s) | 25.679058 | 0.069489 |
| Whole-worker observed RSS GiB-s | 7.878246 | 0.00032747 |
| Whole-worker observed PSS GiB-s | 7.851607 | 0.00028852 |
| Warm observed RSS / PSS GiB-s | 4.407414 / 4.397010 | 0.00027621 / 0.00024473 |
| Maximum observed gap (ms) | 245.019 | 3.210 |

The two sampled workers on each side yielded valid whole-life
observations. Gaps >50 ms are excluded, never filled. Native startup
and first phases only had a valid interval in one of two sampled
workers each; report those phase costs as partially observed and avoid
an unqualified full-residency or memory-area ratio. Unsampled timing
and sampled process-memory integrations are intentionally not combined.
The exact sample arrays, per-worker CPU, RSS/PSS observations and
AB/BA completed pair checkpoints are retained:

- [Full raw final report](benchmark-evidence/wave6-group-cost-small-real.json.gz),
  SHA-256 `d877b722c9b89ed1a40b8f7f7cf2ea84459c7510656abeb6ba940977d0e2e943`.
- [Incremental actual paired checkpoint](benchmark-evidence/wave6-group-cost-small-real.jsonl.gz),
  SHA-256 `115b293cb3c73bd030a3107c41143c366048339f41b28989b0cf6eccc8f8384a`.

All six checkpoint pair objects exactly equal the final report raw
rows, both phases have balanced order and the declared sample counts,
post-verification and completion markers present. The dense lane uses
its own generous deadline and independent fixed source and pair
checks; its evidence cannot be inferred from this small trial.

#### Actual paired pinned upstream dense grouping worker, sixth continuation

A separate isolated run completed **exit 0, 153 s** on 2026-12-31,
with four unsampled AB/BA pairs (4 warm requests each) and two
independently sampled AB/BA pairs (16 warm requests each), all ready,
first and warm reports exactly matching the independently expanded
12,907-byte fixture (two groups of 128 selected updates and the held
control). The same pinned upstream/Node/native executable identities
as the small comparison were reverified before and after; the original
native per-pair memory gates passed without modification. Other local
Rust/Node workloads confirmed stopped during the quiet slot, but these
remain shared-host scoped observations rather than portable absolute
performance promises. Setup/post verification took 0.869/1.487s outside
worker phases. Fixed dense snapshot SHA-256
`d69627c26d2580ba3d2a09a085db47fd25c4eadbada0e808aa66140a2c61125d`,
expected normalized result
`e6d2894bc8c436b11f484a4cee613d7f0d32f6aab08faefd98c45f2b23b3e28c`,
actual source worker
`f7f82205c9e9a36c30d693712c377db209f4e361c15bfe201349e7ac40b7c57c`.

| Unsampled exact same dense scope | Pinned Renovate | Renovo |
|---|---:|---:|
| Startup p50 / p95 (ms, 4 each) | 6,118.083 / 8,076.084 | 2.610 / 3.920 |
| First request p50 / p95 (ms, 4 each) | 1,914.269 / 2,459.505 | 3.512 / 4.405 |
| Cold startup + first p50 / p95 (ms, 4 each) | 8,315.521 / 9,936.568 | 5.702 / 8.325 |
| Warm p50 / p95 (ms, 16 each) | 1,913.869 / 2,454.017 | 1.261 / 2.077 |
| Warm serial throughput (requests/s) | 0.526 | 762.911 |
| All four reaped workers user / system CPU (s) | 74.121018 / 11.388602 | 0.016668 / 0.032581 |
| Maximum live worker HWM (KiB) | 729,628 | 6,088 |
| Maximum wait4 HWM (KiB) | 729,108 | 25,132 |

The native live-HWM ratio is 0.834%, within the same original native
<=65,536 KiB and <=25% upstream cap in every pair. The wait4 native
25,132 KiB equals the independently observed no-op launch floor;
neither this high-water mark nor the live peak is subtracted or added.
The dense native short phases have coarse `/proc` CPU tick resolution;
retain the exact reaped whole-worker CPU times above and avoid
interpreting a zero tick as zero work. Warm throughput is serial
round-trip request throughput, not startup or concurrent capacity.

| Independently sampled 2×16 scope | Pinned Renovate | Renovo |
|---|---:|---:|
| Warm p50 / p95 (ms, 32 each) | 1,814.373 / 2,441.338 | 1.071 / 1.917 |
| Whole worker user+system CPU (s) | 97.838918 | 0.060434 |
| Whole-worker sampled peak RSS / PSS (KiB) | 1,354,820 / 1,353,697 | 5,892 / 5,289 |
| Whole-worker valid observed intervals | 3,642 | 35 |
| Whole-worker observed duration (s) | 77.844051 | 0.094669 |
| Whole-worker observed RSS GiB-s | 58.430788 | 0.00046984 |
| Whole-worker observed PSS GiB-s | 58.348281 | 0.00041756 |
| Warm observed RSS / PSS GiB-s | 50.601694 / 50.542910 | 0.00039609 / 0.00035516 |
| Maximum observed gap (ms) | 130.737 | 3.982 |

Both sampled workers per side have valid whole-life observations. The
sampling interval target remains 2 ms; gaps >50 ms are excluded, not
filled or assumed zero. The upstream warm sampled p50 and HWM differ
from the independent unsampled run, which uses fewer warm requests and
separate timings; no timing or area data is mixed across these phases.
The observed GiB-second values are for observed intervals only, not a
full lifetime integral or universal ratio.

- [Full raw final report](benchmark-evidence/wave6-group-cost-dense-real.json.gz),
  SHA-256 `aa290d9ff1f5549ee91d5113318394637eb827457a98f04bac6c97710733022c`.
- [Incremental actual paired checkpoint](benchmark-evidence/wave6-group-cost-dense-real.jsonl.gz),
  SHA-256 `a1944888bd22806c8ce0722dbbfcc695fc812c3017986cf7278451411a1dc357`.

All six checkpoint pair objects exactly matched the final report raw
rows with balanced AB/BA orders, declared samples and explicit final
verification/completion markers. Thus both independently measured small
and dense **same-observable grouping-projection pinned workers** now have actual
native/upstream measurements, not plan-only wall times or simulated
source outputs. The separate wider equivalent public npm cold operator
benchmark is still only prepared (16 verified inputs); its actual
performance and other manager/workload/registry/SCM scopes cannot be
inferred from these grouping measurements.

#### Comparability audit: equal observed projection is not equal implementation work

The unusually large measured ratios above warrant a strict boundary
check. The raw scripts and fixed source show **same fixture and exactly
equivalent normalized grouping/warning projection**, but **not the same
amount of internal work or full source execution semantics**. These are
valid implementation-level wall/CPU/RSS observations for this
restricted output task. The figures must not be presented as a pure
branch/group algorithm speedup, an equal-work instruction benchmark,
all-feature Renovate replacement, actual production CLI/deployed image
speedup, network/SCM throughput, or package-update end-to-end ratio.

The exact pinned upstream source (`groups_oracle.PROBE`, used by
`group_benchmark.node_worker`) parses the embedded snapshot and config
every request. It constructs repository defaults with `getConfig` and
`mergeChildConfig`, parses/extracts the npm manifest, normalizes the
dependency names, and directly populates each extracted dependency's
`updates` list from the **known one synthetic minor candidate**. It does
**not** run the original full datasource lookup, range resolution,
version filter/bucket/generate-update path. It then executes real
`branchifyUpgrades`: `flattenUpdates` merges manager/file/dependency/update
configuration, applies matching rules and datasource defaults and does
branch-name/template processing. `generateBranchConfig` also derives
branch-level metadata, constraints, commit messages and PR-title data
that are not returned in this comparator. The worker subsequently
projects only `{name, updates[{dep{manager,datasource,name,current,file},
next}], warnings}` from the real branch result. No registry or SCM
operation is exercised by the fixture. That additional original
branchification/metadata work can contribute substantially to the
measured ratio, and was not separately instrumented or subtracted.

The exact Renovo `examples/group_benchmark.rs` is a **release-mode
library example, not the full Renovo CLI**. Each request reparses the same
raw snapshot (`serde_json::from_slice(black_box(bytes))`), extracts
`package.json` via `providers::extract`, and runs
`planner::plan_with_diagnostics(config,deps,releases)`. Its native planner
does its own finite release/candidate and policy/group computation on
the captured release map. `Group` is intentionally only `name` plus
`updates`; unlike original `branchifyUpgrades`, this example does not
produce the full branch configuration/commit/PR/shared-constraint
metadata. Thus upstream is given candidate updates in advance, while
native computes them; upstream executes extra branch/metadata work,
while native returns a narrower group projection. Neither is an
isolation of identical internal grouping functions. The equivalence
assertion is at the chosen externally visible grouping output, not all
internal states or outputs. A stricter inner-kernel claim would require
matching functions and equally prepared update/config inputs on both
sides without unused metadata work (or compare a richer native branch
result against that full original result); doing that has not been
measured here.

| Dimension | Pinned original worker | Native worker | Comparison boundary |
|---|---|---|---|
| Runtime/launch | Exact Node24.22.3, actual pinned `.ts` modules via `node --input-type=module -e`, source imports before `ready`; `RENOVATE_X_IGNORE_RE2=true`, fatal logs, FS-read permission for prepared source | Exact optimized AOT Rust release example, executable loader and private process setup, standard Rust/Serde/regex libraries | Not a bundled/distributed Renovate CLI comparison; module import, source processing and V8 runtime/JIT vs native AOT/lazy init intrinsically differ |
| Fresh versus warm | New process for each balanced pair; module imports and runtime state initialized, then one first request and repeated warm requests within that same process | New process for each pair; readiness after choosing embedded small bytes or dense env bytes, one first request and repeated warm requests in same process | Fresh-process readiness is not cold disk/cache; OS page caches not flushed, pinned source/executables hashed/read beforehand. JIT compilation, allocator, module and library/lazy caches/GC may differ naturally, not equalized; no forced GC or cache reset |
| Exact input reuse | Identical snapshot bytes embedded into the JS source argument; `JSON.parse(text)` and manifest/config processing every request | Small snapshot compiled into the helper, dense passed through env before `ready`; same SHA bytes parsed anew every request, no helper-level result reuse | Same fixture bytes/catalog and complete repeated input task; code argument vs embedded/env delivery and startup parse differ. Preparation and byte-hash checks are outside per-request timing. Not streaming input file reads each operation |
| Requests and result | Same parent writes one `+` byte/flushed request; Node emits JSON/newline; branch result projected to group/update/warnings | Same one byte/flushed request to persistent example, Rust emits JSON/newline of its native `Group`/warnings | Request latency starts before parent write+flush, ends at complete newline received; includes worker parse, restricted processing and JSON serialization/IPC. Parent JSON decode/normalization/fixture reconciliation occurs **after** the recorded latency; full child lifetime CPU still includes worker startup/exit. No actual repo clone, Git action, registry, install, artifacts, worker pool or lockfile writes in this benchmark |
| Computation/output | Actual branchify/default/rules/template/branch metadata + known candidate from fixture; only projected output emitted | Native candidate selection/policy/grouping/reduced output; no full original branch metadata | Exact canonical group/update/warning **multisets**, duplicate counts and exact selected current/next strings, not identical raw byte order or full branch state. The narrower externally matched result permits implementation/work asymmetry; full behavior is not certified by it |
| Timed unit/statistics | One worker startup/first plus then warm round-trip; actual user/sys `wait4` per reaped child | Same measured boundaries and units | Four unsampled cold-pair samples per side (p95 is near/max small sample), warm small80/dense16 per side; two sampled pairs small160/dense32. Throughput `requests / sum(warm request wall seconds)`, strictly serial, excludes parent validation and startup. It is not requests/s under concurrent load. Worker CPU is CPU-seconds over whole lifetime, not elapsed wall time, not just the grouping inner algorithm |
| Resident memory/I/O | Child `/proc/PID/status` live VmHWM, `wait4` HWM/CPU/block I/O; separate sampled `smaps_rollup` RSS/PSS | Same instrument, native wait4 peak can equal inherited launch floor | Resident metrics cover observed worker process, not system/global memory, parent/checker, or a process-tree/cgroup total; neither a peak subtraction nor unobserved-area interpolation. Source import and binary loader I/O are not made equal. No syscall/device/network trace was collected. The sampled phase may perturb scheduling; separate report protects unsampled timing |

These statements are based on exact readable source, not inferred from
the timing magnitude. Reproduction/audit identities:

| Source | SHA-256 |
|---|---|
| [`scripts/group_cost_benchmark.py`](../scripts/group_cost_benchmark.py) | `d9793135c7ac296fdd2fa3dfb7b42dabc9017764882d7843034c5001f5cd0c51` |
| [`scripts/group_benchmark.py`](../scripts/group_benchmark.py) | `d3683e263c0d7a36d37683ad6de667cbede98ada854a55b92b03a40eef399f45` |
| [`scripts/groups_oracle.py`](../scripts/groups_oracle.py) | `1abbb676c9f086a307ead1e4b91af83566e788d0caac7e18ff690ee31f33bcd7` |
| [`scripts/compare.py`](../scripts/compare.py) | `da4e8db062fee61b053086e18e186c0f9e1002a34dd8f9d98f5a5f3a50109e5f` |
| [`examples/group_benchmark.rs`](../examples/group_benchmark.rs) at f81676ba | `b7d6dbf382cd753be94281905fa8139a3ea02c061b41620a413513ee4865e6a8` |
| Native `src/lib.rs` Group shape at f81676ba | `2c30631f31df9e6278c531741d9a1808ce9fb3cb15eacb56a2b43a616c40ffaa` |
| Upstream f9ee `lib/workers/repository/updates/branchify.ts` | `2eabd4b2ddbc68b69457422abe280fe39e5da37e22d1c09d0eca87320435f78e` |
| Upstream f9ee `lib/workers/repository/updates/flatten.ts` | `a10c8c554a807696dc303786a40a14a25dbdb4080f8a9a9fde23942d19cb9c3b` |
| Upstream f9ee `lib/workers/repository/updates/generate.ts` | `580b32586ef90c16dbe94a7f2d0d89b066ea745534c0d28efe2d947e5d4d356c` |
| Upstream f9ee npm `extract/common/package-file.ts` | `5325a41742bb05c74c4684dc5ca0f1ee6d9860a5d5cdfc445decf13fead98c32` |
| Upstream f9ee `lib/config/defaults.ts` | `92a88a6ebeed7a555503a3967ab0fa19083e05c0537cb9e8fd067d7277a3a1b0` |

The actual **warm median request** ratios in the isolated unsampled
runs are therefore approximately 255× in the small and 1,518× in the
dense restricted harness, with original/native p50 respectively
47.063247/0.1845065 ms and 1,913.869148/1.260765 ms. The actual serial
warm throughput ratios are approximately 273× and 1,451×, respectively
15.342519/4,181.354983 requests/s and 0.525668/762.910641 requests/s.
These units and sample counts matter. Because the original performs
branch metadata work the native helper does not, do **not** summarize
as "Renovo is 1,500× faster than Renovate" or infer an algorithm-only
factor. The values report different implementations of the exact
observed grouping result, with real original calls and actual paired
resource evidence. Native full-feature task comparability, candidate
selection, artifact edit, policy, Git/SCM and operational resource gates
remain independent. The prepared colder public npm task adds real
original lookup/current/filter/generate/update-dependency and an exact
manifest edit comparison, but has not been timed yet; even it must label
child invocation and internal work differences rather than equating
unobserved functionality. A broad production performance claim would
require stronger equivalent complete-task output and representative
workloads, API/config coverage, and separately collected end-to-end
measurements.


#### Compact exact raw evidence storage

The two full final raw reports and paired checkpoint streams above are
recorded as deterministic gzip members (mtime 0, normalized OS byte255;
identical decompressed original bytes). Each previously stated SHA-256
of those four raw reports is the **uncompressed exact data digest**,
not the compressed file digest. The original raw JSON/JSONL files remain
in the independent working evidence copy. The remote package never needs
to store uncompressed duplicates. Each exact gzip was decompressed and
byte-compared to the original before this compact evidence was committed.

| Evidence gzip | Raw B | Gzip B | Raw SHA-256 | Gzip SHA-256 |
|---|---:|---:|---|---|
| wave6-group-cost-small-real.json.gz | 377992 | 37297 | `d877b722c9b89ed1a40b8f7f7cf2ea84459c7510656abeb6ba940977d0e2e943` | `018eaea9a34770ee353c8def66974fcc5c43aa535ae6f466ae3a285fa320b284` |
| wave6-group-cost-small-real.jsonl.gz | 119582 | 32653 | `115b293cb3c73bd030a3107c41143c366048339f41b28989b0cf6eccc8f8384a` | `34498590fc023d484339232247c4c53b4321f50e2f0f59e93ddea4a06e93e9e1` |
| wave6-group-cost-dense-real.json.gz | 552563 | 57719 | `aa290d9ff1f5549ee91d5113318394637eb827457a98f04bac6c97710733022c` | `53f5e4e253cf7de69cafd02587f8f99439d4a5f52aa1ac90a85a6a9f514dbc90` |
| wave6-group-cost-dense-real.jsonl.gz | 152702 | 50981 | `a1944888bd22806c8ce0722dbbfcc695fc812c3017986cf7278451411a1dc357` | `d661c826d809a6e60dd3ceecff152a86527cd78820e7677488e315019f7155ff` |

#### Public cold operator actual non-quiet correctness smoke (no timing result)

The prepared public npm task driver originally treated all child stderr
as a failed comparison. A real pinned original `currdir-mcp-server`
`bump_both` smoke had successful exit0 and exact parsed source output,
but emitted the single original logger-before-initialization message.
The exact pinned `lib/logger/renovate-logger.ts` SHA-256
`cf8be7f72f15773718ad1b33e290d10bdc71e4d520afa633320a1ae60ac00ec7`
queues log calls before its application logger initializes and intentionally
prints this one console warning. The existing original-source probe does
not initialize the complete application logger. Observed exact stderr110
bytes SHA-256 `666c6b228f50176cd4e93d2343cfa06b68da397007f74aaad39fa96db28b8945`.
The corrected driver admits only that exact fixed pinned-original note
(and empty stderr), records its class, bytes and SHA, and still rejects
any additional/unexpected stderr, native stderr, nonzero exit,
malformed or different result, and unbounded output. This does not
initialize additional original application work or suppress arbitrary
runtime errors. Child stderr is bounded before classification. Driver
SHA-256 `b9f7fc27584e372af27912541c1a222cde57ccab71b7cf2e906ed3cd3f2b05df`;
actual unit/fake-worker checks **6/6 passed**, including rejection of
extra diagnostics or the same original note on the native side.

An actual one-pair **non-quiet correctness-only smoke**, against the
fixed prepared f9ee source/Node24.22.3 and the exact wave6 optimized
Renovo binary, then matched the six public declarations, four selected
changes and final manifest-byte SHA-256
`8b16b8d4c31f8079f1d67adb7b7e56faad84bfd54e45747b09516295b6001f3a`
and normalized report SHA-256
`db1ed74b11908ea7188241ccd61f900509332b209341781e9088b6b2c39c61f0`.
The original ran one cold Node source invocation; the native side ran
three cold CLI invocations (extract, plan, conditional patch). Both
executables/source were reverified after the exact same operator
result. The original's single expected note was explicitly classified;
no actual task result mismatch or extra native path edit occurred.
This was a correctness smoke in shared work; all timing/CPU/residency
metrics deliberately discarded, not a published performance comparison.
The actual full 16 cases and isolated balanced AB/BA timing/independent
sampled memory runs remain to be completed. The complete original and
native execution scopes are still different internally, as in the
comparison audit; only the specified return/manifest projection is
claimed equal for this actual case.

#### Synthetic direct npm scale with real equivalent operator correctness

To extend the preceding four small original public projects without
misrepresenting invented input as their actual deployment, the same
operator driver now supports `--synthetic-count 32|128|512`. It reads
and SHA-checks the same four original public package-lock files, admits
only unique top-level canonical npm paths with matching identity,
non-link stable numeric versions of major>0 (excluding .0.0), and
chooses the first source in sorted project/path order. This yields
613 unique source records, canonical complete-roster SHA-256
`d81721cc300a48236c38fa090df37aaeb35a2a561d35c80d58d062b3834676f7`.
The selected sorted prefixes are nested; each becomes an inert **new**
manifest with alternating dependencies/devDependencies and a strictly
older caret-compatible synthetic floor, a matching synthetic v3 lock
root and top-level version-only entries. No package code, archive,
installation, registry, package manager solver or actual public project
execution occurs. The declared workload is artificial direct-manifest
processing at increasing scale, not real public graph/lock regeneration
or complete Renovate repository action. The original project path is
unchanged by default. Native and original use the exact same checked
normalized outputs and actual source/CLI entry points as above.

| Synthetic direct dependencies | Fixed roster SHA-256 | Native bump/floor snapshot bytes |
|---:|---|---:|
| 32 | `8280474f0d6cf03f025ebf135ce938f17823a0a24f137f65f2c755d539ae389d` | 9,135 |
| 128 | `ff2e6c60d39f5a0b7f7be6a41e380ced60dc3513d3c0742e0c3986b9a67cd649` | 30,588 |
| 512 | `2b0669c7710899721fc337c87616941dd931003dddf9b6d494b99078b1a4dbf9` | 105,511 |

Each count has four planned modes (auto/bump × installed / floor+installed;
12 fixed inputs total), with exact source, snapshot, selected roster
and both comparator input digests in [32](benchmark-evidence/npm-scale-32-preflight.json),
[128](benchmark-evidence/npm-scale-128-preflight.json), and
[512](benchmark-evidence/npm-scale-512-preflight.json) preflight records.
The fixed pinned original source f9ee, official Node24.22.3 and wave6
release artifact SHA-256
`ab5962d2c5df9e493a2f6a28273d93733b9c79644cd95bf9fc914f4a110eeca9`
were verified outside task timing.

An actual non-quiet correctness run executed one bump/floor+installed
pair per size sequentially, not a timing sample: the pinned original
source ran one worker with real extraction/range/lookup/edit and
Renovo ran its real extract/plan/patch command sequence (three children).
All declarations, changes and resulting manifest bytes matched, and
source and executable identity were reverified after all three.

| Declarations/changes both implementations | Exact matching manifest SHA-256 | Normalized report SHA-256 |
|---:|---|---|
| 32 / 32 | `d247d1d7016009fb7edf72c67dec43ef48ad6b681cdd0c4d0b5e0e5f25dd906a` | `43d351bd025fbd6360291a90b027aff7b3075b5f115f27ea8392cf0442bfe9ab` |
| 128 / 128 | `fbd5be896a4e02c7d3c577602b22981306d2e8062d421825aff7a9bb5c2adb47` | `da966284acb4b5a4bced0284b5b5be62f6c30b7af6a0f963db11eaf038a02c9c` |
| 512 / 512 | `b9d4baf5d8ff0b478d6a2c9b528d2dd9641a504752ca3f51dd4401174c034dbd` | `b0f85a1197097ee4b148948807210d2d21c224c0cc4217a0a28f3c72c96ad90a` |

[Actual correctness events and mode input identities](benchmark-evidence/npm-scale-actual-correctness.jsonl)
retain no measured timing statistics. Upstream emitted only the exact
pinned uninitialized-logger note; all native stderr was empty.
The workload is independently reproducible with the existing driver,
fixed paths and SHA arguments plus `--synthetic-count <N> --case bump_both
--correctness-only`, which discards timing and checks both full reports.
This smoke's correctness CLI logic shares the same actual operator
function; the preserved event stream came from its direct invocation.
Actual quiet balanced timings and sampled memory are still pending:
no throughput, latency, memory residence, full workload or performance
improvement claim is made. Eight unit controls pass, including fail-closed
mismatching normalized report and synthetic alias/link/nested exclusions.

### Actual latest optimized equivalent cold public + synthetic scale

The isolated quiet run with A/C/E stopped (explicit handoff), 17:51:14–
17:54:13 UTC, completed **exit0 in 179 seconds**. The fixed candidate
release is commit
`6fc215d2d50e4aee43bd3cd30bdb33f915c98e7d229c3783d59a8960a44df122`,
locked official Rust1.101/mold optimized executable, size 18,579,680,
SHA-256 `0ab144e68ec02aea3377774103a1b131bb501b5c8369b5d09b187996cd270217`.
It is the candidate artifact, not a deployed or signed production
release. Original pinned f9ee source and exact Node24.22.3, same scope
as previously described. Driver `public_npm_operator_cost.py` SHA-256
`21fcc43a1aecfac32b4d951df2e8bd17fb30b0a1366605f64fd2212cbbae55e5`,
measurement commit `032a8e9800ff7595a78805985e59e390b4f1747b6ea6351b19cdb771c030984d`.
One original public project (currdir-mcp-server, six declarations/four
edits) and the three inert synthetic direct counts each ran the single
`bump_both` approved mode. **All 24 actual pairs** completed: per case
four independent unsampled balanced AB/BA pairs and two additional
independent sampled AB/BA pairs. Every pair matched full canonical
declaration identities, changes and resulting manifest-byte digest;
all repetition normalized report digests matched the prior actual
correctness evidence. The source and executable digests were reverified
before/after each case. No pair was discarded, timed out or converted
into a result. The four final reports and four checkpoints match every
raw pair exactly; [manifest of exact decompressed evidence hashes](benchmark-evidence/repaired-cold-npm-evidence.json)
links deterministic gzip evidence (179,376 compressed bytes for 1,278,223
raw result/checkpoint bytes), plus [run metadata](benchmark-evidence/repaired-cold-npm-run.meta).
The driver measures the complete cold observable task, including Node's
actual source import, manager extraction, current/filter/bucket and edit
logic versus native's three real CLI launches. It is not bundled Renovate
performance, cache-cold disk, equal internal algorithm work, full
package-manager installation/lock solver, network, SCM, or real service
throughput. OS cache/background work outside our agents was not controlled.

#### Unsampled cold task wall, CPU and wait4 peak

Wall p50/p95 are milliseconds per completed task; four data points per
side (p95 is the maximum). Throughput = four serial actual tasks divided
by their summed task wall time, not concurrency or warm throughput.
CPU is summed user+system seconds across all reaped children for four
tasks, separate from wall. Wait4 peak is largest child high-water KiB,
not summed across native's 12 sequential children, and native inherits
a roughly 25,400–25,576 KiB launch floor (recorded no-op), not a
subtracted estimate of its real resident memory. Each original side
uses four children; native uses 12 because every selected case changes
its manifest and runs extract/plan/patch.

| Scope | Original/native p50 (ms) | Original/native p95 (ms) | Original/native task/s | Original/native total CPU (s) | Original/native wait4 peak KiB |
|---|---:|---:|---:|---:|---:|
| Public currdir 6 | 5965.94 / 12.08 | 6598.10 / 15.40 | 0.1735 / 81.9701 | 31.2998 / 0.04154 | 430980 / 25400 |
| Synthetic 32 | 5780.94 / 22.22 | 7692.77 / 35.25 | 0.1620 / 42.3041 | 33.1419 / 0.06456 | 448636 / 25548 |
| Synthetic 128 | 7537.90 / 80.48 | 9016.13 / 88.49 | 0.1363 / 13.0787 | 41.1014 / 0.28635 | 447816 / 25416 |
| Synthetic 512 | 7857.85 / 560.90 | 8021.85 / 678.69 | 0.1322 / 1.7396 | 39.2057 / 2.27151 | 451796 / 25576 |

Observed serial task throughput ratios are ~472.5x, 261.1x, 95.9x and
13.16x respectively, with p50 latency ratio ~494.0x/260.2x/93.7x/14.0x.
These are only the chosen same-observable cold task at these sizes;
the Node startup/import cost and extra original source work, native
three-launch cost, native intermediate JSON bytes and distinct runtime
memory patterns all materially affect the ratios. The raw per-side
user/sys times, input/output block counts and transport bytes are
retained. No causal algorithm-only, universal, or exact invoice
claim is made. In particular the 512 improvement is smaller and its
native scaling warrants an optimization, not a completed P15 gate.

#### Separate sampled resident-cost observations

Only contiguous valid child intervals (maximum 50ms allowed gap) are
integrated, never across process launches or unknown intervals. The
largest interval-observation sample peaks are actual RSS/PSS readings
on those intervals, not an exact true peak or global process-tree RSS.
The two sampled pairs perturb task timing and are not folded into the
unsampled table. `children observed/expected` indicates whether valid
area was observed for each sequential child. A missing child remains
unknown; even the fully observed-children cases have unobserved time
gaps, so the area is a lower-bound observation, not a complete RSS
residence integral or reliable ratio for total task cost.

| Scope | Original/native RSS peak (KiB) | Original/native PSS peak (KiB) | Original/native RSS GiB-s observed | Original/native PSS GiB-s observed | Original/native children observed/expected |
|---|---:|---:|---:|---:|---|
| Public currdir 6 | 431268 / 11324 | 430131 / 10728 | 2.613679 / 0.00009357 | 2.601649 / 0.00008174 | 2/2 ; 3/6 |
| Synthetic 32 | 445628 / 11976 | 444491 / 11363 | 2.761442 / 0.00011708 | 2.749323 / 0.00010688 | 2/2 ; 5/6 |
| Synthetic 128 | 443860 / 12104 | 442723 / 11501 | 3.948029 / 0.00093057 | 3.930005 / 0.00088182 | 2/2 ; 6/6 |
| Synthetic 512 | 441728 / 12708 | 440591 / 12105 | 3.924183 / 0.02112384 | 3.907751 / 0.02009823 | 2/2 ; 6/6 |

Original/native valid observed seconds per two tasks were respectively
11.751/0.0283, 11.764/0.0247, 17.486/0.0907, 15.904/1.7907. Largest
observed timestamp gaps (ms, including skipped intervals) were
69.308/2.612, 138.200/2.876, 106.758/16.561, 79.441/59.743; above
50ms never contribute estimated area. Especially short public and
32-input native children have missing intervals. Do not draw a total
memory-residence reduction ratio from these incomplete samples.

#### Native scaling diagnosis: stage timing and exact source call path

| Scope | Native extract p50 ms | Native plan p50 ms | Native patch p50 ms | Four plan CPU s | Four patch CPU s |
|---|---:|---:|---:|---:|---:|
| Public currdir 6 | 5.098 | 3.431 | 2.830 | 0.01504 | 0.01104 |
| Synthetic 32 | 5.688 | 7.800 | 5.491 | 0.02240 | 0.02248 |
| Synthetic 128 | 7.464 | 35.390 | 27.583 | 0.14892 | 0.10976 |
| Synthetic 512 | 5.191 | 276.281 | 275.393 | 1.11829 | 1.13251 |

At 4x input from128→512, native plan and patch time grow ~7.8x/~10.0x,
while isolated extract does not increase in these samples. This is
consistent with the exact candidate source path: CLI plan uses
`publish::check_plan`; patch repeats extraction/planning and uses
`publish::reconstruct_with`. `providers::npm_batch::visit` currently
accepts only unprefixed canonical exact three numeric components and
therefore rejects **all** synthetic caret declarations from its fast
path (the three frozen selected rosters contain no excluded tool
registry identities). Both fallback paths then sequentially call
`transform` → `edit_scoped` → `locate`/JSON scan of the entire evolving
manifest and copy it for each update, so a single N-update manifest
has N full scans/copies rather than one. The static branch/call count
is established; no performance causation is claimed for a new change
until same-source, same-flags pre/post reproduction. The narrow proposed
optimization would keep existing unprefixed exact fast path and allow
only same canonical caret/tilde prefixes on stable numeric3 old/new
labels, preserving existing one-manifest/non-Bun/non-tool guards,
full raw matched spans, stale/ambiguity checks, exact source output and
sequential fallback for unsupported/complex changes and observer vetoes.
Paired native-only measurements and exact full source/native equality
must follow before a performance claim for the optimization.

### Measured native-only causal fix for same-operator range batches

The source audit above identified the actual narrow fallback: exact
unprefixed numeric3 edits already had a one-scan batch, but every
canonical caret synthetic declaration fell onto N sequential full-file
scans/copies in both plan dry-run and patch placement. The independently
prepared candidate `b5e8b2ee82c53d767c1b9e2403dde18f6101fcc1ccf70f7416d8c0ff29566c01`
has **one changed Rust file** over the exact earlier optimized source
`6fc215d2d50e4aee43bd3cd30bdb33f915c98e7d229c3783d59a8960a44df122`:
`src/providers/npm_batch.rs`, SHA-256
`1c2ecffbefd8b5ccc2fd13d0f42d4f881235df6b813faf0d10fb2befeca4fb88`.
Only its existing shape predicate is broadened to the same canonical
exact/caret/tilde stable three numeric components. Numeric-only
replacement with the original operator matches emitting the entire
*exact matched raw span* with the same operator. Existing full source
locate/EOF scan, unique target, duplicate/ambiguous/stale/empty checks,
non-tool, non-Bun, single manifest and sequential fallback behavior
remain. Observer-driven reconstruction remains sequential with vetoes.
No lock artifact approval, authority, Git operations, unsupported
range widening or generic solver capability is expanded.

Target official Rust/cargo1.101.0, locked offline, same mold, no
path-remap or release-profile override, no incremental, jobs3.
Official focused Nextest **642/642 passed** +13 documented skips
(includes six npm_batch module tests, dense97 declarations/20 aliases,
Unicode escaped key, growing/shrinking labels, all four sections,
forward/reverse order and inverse exact bytes; actual publish dry and
reconstruct vs sequential, stale/ambiguity/duplicate/tool/Bun/peer,
multi-file/observer veto). Whole-workspace/all-target/all-feature
Clippy `-D warnings` actual pass41.13s. The same release build command
as earlier, including the three examples, completed2m57s, candidate
artifact 18,579,328 bytes, SHA-256
`2395b26495c9535cc2a150ede5713e75be4fc89b9e4589cdc1b26104df282fcc`.
Before artifact was 18,579,680 bytes, SHA-256
`0ab144e68ec02aea3377774103a1b131bb501b5c8369b5d09b187996cd270217`.
Both compiler invocations are independently fixed source checkouts
(the checkout directory differs; no path-remap, flags identical),
with the pre artifact protected and the post rebuilt from the exact
candidate module. The dependency lock and production build profile
are unchanged. [Official verification excerpt identities](benchmark-evidence/npm-range-batch-validation.json)
retain actual selected test output and full source-log digests;
this is scoped exact candidate verification, not a hosted full suite
or a distributed release claim.

The second isolated quiet run at 18:08:20–18:08:29 UTC, **rc0, all30
pairs actual**, compared native-before vs native-after only on the same
three synthetic direct inputs 32/128/512 and bump+floor mode. Balanced
AB/BA eight unsampled and two separate sampled pairs per size. Every
result matched the exact previously measured normalized original-source
+native report and input digests; additionally **every native extract,
plan AND patch raw stdout SHA-256 matched before/after and every
repetition**, not merely normalized equality. Frozen public corpus
files, evidence-index hashes and both executables were reverified before
and after. No process runner or source workload changed within the
paired fixture. The new measurement driver
`paired_npm_batch_cost.py` SHA-256
`5f523911f8c7cc558181b3b0b34ca2d7fc1005db3f1efdd151fe1ec538f332e6`
fixes prior reference evidence SHA and exact report identity; it
measures native-only, not a new upstream performance ratio. Two paired
unit controls plus eight base controls passed. Before/after design
includes SHA-256 of child output before parent comparison, same overhead
for both lanes. [Final raw](benchmark-evidence/npm-range-batch-paired.result.json.gz)
and [incremental checkpoint](benchmark-evidence/npm-range-batch-paired.checkpoint.jsonl.gz)
are deterministic gzip, decompressed exact 402,544 raw bytes; every
checkpoint pair matches final result, all 30 pairs. See
[evidence manifest](benchmark-evidence/npm-range-batch-evidence.json)
and [run metadata](benchmark-evidence/npm-range-batch-run.meta).

| Synthetic direct rows | Before/after task p50 ms | Before/after task p95 ms | Before/after serial task/s | Before/after sum CPU s (eight tasks) |
|---:|---:|---:|---:|---:|
| 32 | 28.346 / 15.612 | 37.195 / 31.679 | 36.291 / 54.644 | 0.19505 / 0.11995 |
| 128 | 102.920 / 19.396 | 153.500 / 48.076 | 9.320 / 38.013 | 0.80769 / 0.16550 |
| 512 | **626.458 / 34.020** | **839.116 / 41.646** | **1.550 / 32.479** | **5.02459 / 0.18164** |

Observed p50 improvements 1.82x, 5.31x, 18.41x; eight-task CPU
1.63x/4.88x/27.66x lower, serial throughput 1.51x/4.08x/20.95x.
P95 is maximum of eight data points, not a population tail guarantee.
This is the genuine narrow native-only paired effect; do not multiply
with the separate earlier original-source ratio to invent a new
measured upstream comparison. It is not network/SCM/lock solver/full
repository processing or a general speedup guarantee.

| Rows | Extract before/after p50 ms | Plan before/after p50 ms | Patch before/after p50 ms | Plan CPU sum before/after s | Patch CPU sum before/after s |
|---:|---:|---:|---:|---:|---:|
| 32 | 7.325 / 4.659 | 10.059 / 4.554 | 7.817 / 4.984 | .07130 / .03654 | .06984 / .04056 |
| 128 | 7.485 / 6.013 | 39.544 / 6.697 | 39.627 / 6.432 | .33956 / .06637 | .40898 / .05543 |
| 512 | 6.818 / 6.893 | 305.282 / 11.612 | 299.803 / 7.511 | 2.51802 / .07949 | 2.45676 / .05240 |

In the 512 case unchanged extract median and CPU (.049807/.049755 s),
while both affected stages sharply improve, independently supports the
identified eliminated repeated manifest scans/copies as the cause of
this narrow improvement. Input raw snapshot bytes, output raw hashes,
version labels, chosen groups and selected final manifest remain fixed.
Separate short run conditions and source/checkout flags are explicit;
no claim of precisely identical hardware scheduling or speed causation
outside the tested path.

Sampled phase before/after RSS/PSS interval peak KiB 512:
11,648/11,049 versus 12,940/12,341 (peak slightly **higher**, not lower),
valid interval residence .012604/.011927 versus .00013055/.00012231
observed GiB-s, six of six children observed before/after, observed
seconds1.190316/.020507, max gap4.332/2.361ms. This demonstrates much
shorter observed residence but does not fill unobserved lifetimes or
establish a total GiB-seconds ratio. 32 and128 after had only4/6 and3/6
children with valid observed intervals, respectively. Unsampled wait4
peak23,152KiB for every lane reflects identical inherited launch floor,
not a smaller native RSS result. Actual sampled before/after peak data
and gaps retained. Full reference/current main/other manager and
distribution gates remain distinct; this fix demonstrates a verified
large direct-range edit improvement at exact isolated source only.

The same fixed optimized candidate additionally executed the other three
512-direct modes against the pinned actual original source, one process
pair at a time in a non-quiet **correctness-only** lane while other work
was active. Each independently matched all 512 declared dependency
identities, zero changes, and the same exact unchanged manifest SHA-256
`0b0e63cccbf60f8771785f95e6494d265b3a4913aab4c74e579dd7bd95e688ca`
with normalized report SHA-256
`589d90d1dad7b5e8a755fdbf6947bad241ce6ae8031e3b47e3578b5c0124fe6e`.
[auto installed only](benchmark-evidence/npm-range-batch-512-auto_locked-correctness.json),
[auto floor+installed](benchmark-evidence/npm-range-batch-512-auto_both-correctness.json),
and [bump installed only](benchmark-evidence/npm-range-batch-512-bump_locked-correctness.json)
retain both side identities and exact fixed source/executable inputs.
Each original side had one process and only the exact pinned logger
notice; native had two actual CLI children (extract and plan; no patch
for empty plan), empty stderr, both exact normalized reports, and
before/after source/executable identity verification. The previously
measured bump+floor actual 512 changes and subsequent native optimized
byte-identical paired result are separate. Thus all four reviewed
512-case modes now have actual equivalent correctness evidence, not
just preflights; the three no-op modes were **not** measured for
performance and no latency/resource claim follows from them.

#### Broader frozen large-four regression guard for the same batch change

To check the narrow caret optimization against the pre-existing broad
4096-declaration fixtures rather than infer from the 512 synthetic npm
result, a separate brief coordinated quiet run (actual 18:24:53–18:25:01
UTC, unsampled and sampled both rc0) compared the **same** two immutable
native optimized artifacts 0ab144… / 2395b2… from 6fc215d2 / b5e8b2ee.
The old historical wave2→5 mixed aggregate difference is separately
pinned and not compared as a causal sample here. Existing fixed
`paired_planner_performance.py` SHA-256
`fe05ece83b8f97d164e08560289061faf14e3f201209c615d67d936af632326e`
and current integrated `parallel_memory.py` SHA-256
`77cc260f0cc7e5b6a6b00052b2245a6df45c1468e292fa20f2e51579686ea697`
were unchanged from exact pre source and used without new production
or driver changes (50ms sample-gap cap retained). A/C/E confirmed idle.
Each of twelve unsampled balanced AB/BA rounds profiled four simultaneous
actual `plan` child processes on sparse, dense, mixed-colocated,
mixed-separated; independent preflight audits and all actual raw
report hashes matched before/after **and the prior historical fixture
input/report pins**. Each side ran48 plans, exact combined report bytes
80,725,260 and input bytes11,619,360, zero block I/O operations.

| Aggregate four-way plans | Before | After |
|---|---:|---:|
| Plans/s (48, twelve batch spans) | 45.658 | 46.978 |
| Total CPU s | 3.278570 | 3.035646 |
| Median child latency ms | 55.521 | 55.976 |
| p95 child latency ms | 191.407 | 112.648 |
| Max individual wait4 RSS KiB | 13,364 | 13,436 |
| Max sum individual peak KiB (not concurrent RSS) | 51,852 | 51,856 |

Observed throughput +2.89%, total CPU −7.41%, median latency +0.82%
and unusually noisy p95 lower in this sample, not a guarantee. Aggregate
risk check: **no broad four-way aggregate regression observed** for the
batch-only source change, not proof for all workloads. Per-case CPU
and medians are retained rather than hiding contrary cases:

| Fixture (12 child measurements each) | Median ms before/after | p95 ms before/after | CPU s before/after |
|---|---:|---:|---:|
| Sparse | 56.233 / 58.803 | 239.650 / 118.795 | .844526 / .800242 |
| Dense | 45.252 / 41.673 | 191.407 / 104.496 | .636933 / .569197 |
| Mixed-colocated | 63.053 / 60.572 | 166.523 / 206.821 | .837421 / .874928 |
| Mixed-separated | 56.082 / 58.443 | 314.409 / 98.094 | .959690 / .791279 |

Mixed-colocated per-case CPU increases ~4.48%, p95 is max in each
12-sample case, even when median improves; sparse/separated median
slightly increases. No monotonic per-case improvement is claimed.
Earlier historical residual remains open as a different source/build
comparison and cannot be labeled fixed by this guard.

Separate sampled two balanced pairs used the existing actual
`observe_integral` and `summarize_area` on the same child identities
and exact audited output hashes; no sample included in unsampled
throughput. Full-four simultaneous swept peak RSS51,320→51,060KiB,
PSS26,160→25,948KiB; valid observed child seconds.637654→.471590,
sampled RSS area .00649370→.00493215 and PSS area .00325867→.00256506
GiB-seconds. Mean sampled child resident RSS/PSS10,678/5,359→10,967/5,703
KiB (slightly higher, disclose). Complete four-worker sweeps35→28,
valid samples150→135, max gap11.14→10.01ms under50ms cap. These values
cover only observed child intervals, not full process-tree memory,
unobserved intervals or billing/cgroup cost. Same-live-set full width
sweep and per-child interval area are different metrics.

[Exact twelve paired raw per-case report](benchmark-evidence/npm-range-batch-broad-guard.unsampled.json.gz),
[separate two sampled raw per-round evidence](benchmark-evidence/npm-range-batch-broad-guard.sampled.json.gz),
[run identity](benchmark-evidence/npm-range-batch-broad-guard.meta) and
[decompressed hashes](benchmark-evidence/npm-range-batch-broad-guard-evidence.json).
The first reuses established `--focus-large-four --rounds 12`; the
second calls the same fixed `large_cases`, `observe_integral` and
`summarize_area` on identical audited frozen cases in AB/BA order. Both
executables reverified after every relevant run. This supports narrow
batch integration but does not replace current-main full compatibility,
coverage/proof, synthetic/release safety or performance gates.

### Direct original-versus-post exact 512-declaration cold operation

To avoid multiplying the earlier original-versus-pre ratio by the
separate native-only acceleration, a **new actual direct paired
measurement** used the same pinned Renovate source
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, fixed Node24.22.3 SHA
`a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01`,
and independently built optimized post-batch source
`b5e8b2ee82c53d767c1b9e2403dde18f6101fcc1ccf70f7416d8c0ff29566c01`
(manifest binary SHA
`2395b26495c9535cc2a150ede5713e75be4fc89b9e4589cdc1b26104df282fcc`).
The coordinated quiet 18:42:19–18:42:59 UTC run exited0; all four
unsampled and two separately sampled pairs completed in balanced AB/BA
order. No other project build/oracle was active by explicit coordination;
host isolation, clock rates and external background work are not
guaranteed. Setup validation was separately 0.962s. Each side is
**cold per task**, not an amortized/warm daemon.

The complete 613-source roster and exact same selected512 roster
from four fixed public package locks, snapshot, comparator input
bytes/digests and source-probe digest equal the earlier corresponding
512 case. Both sides produced the exact normalized declarations,
changes and resulting manifest observable (SHA
`b0f85a1197097ee4b148948807210d2d21c224c0cc4217a0a28f3c72c96ad90a`)
in **every** pair, identical to the earlier 512 case. The actual
fixture is a synthetic selected direct dependency manifest with
canonical caret ranges and **bump, locked-plus-catalog** semantics,
not an actual giant public project or all npm features. The already
separately verified three no-op modes were not included in this
speed measurement. All original stderr was the single pinned logger
notice; all native child stderr was empty. Input sizes were the same
within each side (84,033 original /105,511 native bytes per task)
but scheduling and internal transport are not identical.

| Actual unsampled measure (4 tasks per lane) | Pinned original | Optimized candidate |
|---|---:|---:|
| Wall p50 per operator task (ms) | 6127.125 | 26.094 |
| Wall p95 per operator task (ms; maximum of four) | 7878.426 | 45.500 |
| Serial task throughput (tasks/s) | 0.160076 | 33.689991 |
| Summed child user CPU (s) | 25.983227 | 0.029658 |
| Summed child system CPU (s) | 5.743170 | 0.066248 |
| Summed child CPU (s, four tasks) | 31.726397 | 0.095906 |
| Largest wait4 child RSS high-water (KiB) | 451288 | 25644 |
| Reaped child count | 4 | 12 |
| Total child stdout bytes | 175648 | 967384 |

The directly observed p50 latency ratio is **234.81x**, p95
173.15x, serial throughput 210.46x, and summed child CPU 330.81x
for this selected scope. The original takes one fresh Node worker
per task (including source module import/runtime work), native three
fresh sequential CLI processes (extract/plan/patch and intermediate
JSON); each reuses the same frozen input, with no warm result cache,
external registry request, package installation, Git remote operation
or platform orchestration. Task outputs are equivalent only in the
explicit normalized declaration/change/new manifest contract. This
is not an algorithm-only causal ratio, a full Renovate workflow speed,
or an estimate for other projects/modes. The same-source causal
pre/post native pair independently measures the optimization itself.
The wait4 Native peak includes the measured 25,644 KiB no-op launcher
floor; it is not the process's exact resident peak or a total tree.

#### Separate sampled pair observations

| Actual sampled measure (2 tasks per lane) | Pinned original | Optimized candidate |
|---|---:|---:|
| Valid-interval RSS sample peak (KiB) | 446468 | 11024 |
| Valid-interval PSS sample peak (KiB) | 445346 | 10425 |
| Observed RSS GiB-seconds | 3.3835800 | 0.00014219 |
| Observed PSS GiB-seconds | 3.3706773 | 0.00013135 |
| Observed child intervals (count) | 1344 | 11 |
| Observed child residence time (s) | 12.48331 | 0.02553 |
| Observed children/expected | 2/2 | 6/6 |
| Largest observed sample gap (ms) | 121.676 | 2.387 |

The gap cap is 50ms; larger original gaps, transitions/launch and
unobserved lifetime intervals are not integrated. Even six observed
native children have unknown lifetime portions, so **neither sampled
area is total resident cost**, and no valid complete lifetime, cgroup,
or memory-area ratio is inferred. These separate sampled runs do not
contribute to the unsampled performance ratios.

[Raw result](benchmark-evidence/npm-batch-direct-512.result.json.gz),
[raw checkpoint](benchmark-evidence/npm-batch-direct-512.checkpoint.jsonl.gz),
[raw launch metadata](benchmark-evidence/npm-batch-direct-512.meta),
[progress stderr](benchmark-evidence/npm-batch-direct-512.stderr.gz),
and [exact decompression/source integrity](benchmark-evidence/npm-batch-direct-512-evidence.json)
retain all samples and ordering. The raw launch metadata accidentally
reuses the older driver-commit label 032a8e98; its concurrently captured
script digest `36c03fa4b6ec1ccdd534c81da54b8593a64cf047f5a5e3ca00ad55d38ba4ba1f`
identifies **d6070d72b0873e5ac07811d01e764362ec414a85934a5ec0d958346f9c77d569**
exactly (compared via `git show` with unchanged bytes). The original
raw label remains preserved and explicitly corrected in the evidence,
not silently rewritten.

#### Small actual post-guard workspace mode validation (not a benchmark claim)

The exact urgent known-owner source
`1a8441e2420c9300f6831faf98da997ec1ff3fb440c397d78c7e80f18881c3e4`
binary SHA
`3da449530275d70590e54586c268c7320f00410cddd740dbaca2fb11334f8c10`
actually ran each new mode separately on disposable Git repositories,
2 targets/2 neighboring workspaces, SHA-1 and SHA-256, one warmup
and one timed repeat per operation. All three drivers exited0:

| Separate fixture | Tracked paths | Actual stage outcome both object formats |
|---|---:|---|
| unowned | 16 | positive receipt, 2 changed manifests |
| pending | 18 | exact exit1, empty stdout, constant diagnostic |
| paired | 18 | positive receipt, 2 manifests + 2 paired locks |

All snapshot comparisons and unchanged HEAD/refs/index/worktree
checks passed per driver. This was a **nonquiet correctness check**;
incidental wall measurements in raw JSON are not comparable between
different scopes and do not establish speed or regression at the
historical maximum. New driver 8/8 mocked tests also pass. [Raw small
unowned](benchmark-evidence/git-scale-small-unowned.json),
[pending](benchmark-evidence/git-scale-small-pending.json),
[paired](benchmark-evidence/git-scale-small-paired.json) and
[exact binary/driver/result identities](benchmark-evidence/git-scale-small-evidence.json).
The paired bytes are frozen input/candidate fixtures, not a new
package solver or publication run.
