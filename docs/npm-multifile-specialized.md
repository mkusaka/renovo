# Short replay dispatch and direct npm reconstruction

The [first experiment](npm-multifile-performance.md) measured batched
multi-file edits. The [cutoff experiment](npm-multifile-cutoff.md)
reinstated the pre-existing single-file condition and ordered body, but
four-update CLI latency was still higher. This run compares another
candidate with the same original baseline. It is **not** a simultaneous
comparison among all three candidates.

All four 512-update **multi-manifest** shapes were faster in all
80 repeated pairs. Median CLI ratios ranged from 2.27× to 16.92×.
Reconstruction on two 256-update manifests was also faster in all
twelve direct pairs.

The four-update CLI still had a higher primary median; its separate
100-pair control was closer, and the direct experiment showed no
consistent slowdown on those four edits. On one 512-update file,
however, both the pooled CLI and the initial direct medians were higher.
An independent 100-pair direct repeat (last section) did not reproduce
the one-file median increase, but its pooled p95 was still higher.
**This is not a no-regression result.**

## Fresh-process CLI results

B/A means original/candidate. Fresh launches include CLI startup and
output. First pairs follow plan checks and are **not** measurements
after a kernel cache reset. Repeated pairs alternate order. p50 and
nearest-rank p95, CPU totals (user plus system), peak child RSS and
win counts exclude the first pair. RSS can include a launcher floor.
Wall and CPU times in this section are in milliseconds.

[Primary raw data](benchmark-evidence/npm-specialized-primary.json.gz)
and [input, output, build and timing identities](benchmark-evidence/npm-specialized-evidence.json).

| Shape | First ms, B/A | p50 ms, B/A | p95 ms, B/A | CPU ms total, B/A | RSS peak KiB, B/A | p50 B/A | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 × 512 | 8.913/5.329 | 6.822/6.756 | 68.870/149.713 | 298.571/481.872 | 20812/20812 | 1.01× | 10/20 |
| 2 × 256 | 124.642/7.087 | 110.628/6.538 | 180.037/32.324 | 2571.819/208.723 | 20940/20940 | 16.92× | 20/20 |
| 8 × 64 | 35.977/7.098 | 36.347/7.409 | 55.929/15.475 | 770.009/158.653 | 20940/20940 | 4.91× | 20/20 |
| 32 × 16 | 13.627/7.150 | 16.212/7.130 | 133.347/47.389 | 628.063/241.879 | 20940/20940 | 2.27× | 20/20 |
| 1+255+255+1 | 122.258/8.051 | 122.208/7.345 | 330.925/16.404 | 2892.533/213.900 | 20940/20940 | 16.64× | 20/20 |
| 1+2+1 | 4.160/5.828 | 3.947/4.958 | 9.354/10.461 | 89.104/103.152 | 21068/21068 | 0.80× | 5/20 |

## Repeated CLI controls

`one` is 512 edits in one file. `small` is four edits split 1+2+1.
Both controls have five additional 20-pair runs each. The order of
the controls alternates by block. Pooled results use all 100 repeated
pairs per control, not the primary run or the mean of five medians.
All [ten additional raw runs](benchmark-evidence/npm-specialized-controls.jsonl.gz)
include first pairs. None were removed. The median paired change is the
median of candidate minus baseline within each pair, not the difference
of the two reported medians.

| Case / run | p50 ms, B/A | p95 ms, B/A | CPU ms total, B/A | Median paired A−B ms | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1-one | 5.589/6.091 | 7.313/7.771 | 115.502/118.730 | +0.048 | 9/20 |
| 1-small | 3.087/3.071 | 5.355/5.926 | 64.493/64.505 | -0.053 | 10/20 |
| 2-small | 3.077/3.056 | 5.279/3.605 | 62.897/60.998 | +0.024 | 9/20 |
| 2-one | 5.447/5.745 | 7.166/6.883 | 109.233/112.331 | +0.499 | 7/20 |
| 3-one | 6.711/7.319 | 10.520/10.764 | 132.283/147.698 | +0.890 | 6/20 |
| 3-small | 4.213/4.217 | 68.564/75.446 | 241.056/288.075 | +0.349 | 8/20 |
| 4-small | 3.112/3.212 | 4.203/4.905 | 62.478/60.481 | +0.083 | 10/20 |
| 4-one | 5.456/5.269 | 9.030/7.543 | 113.608/108.895 | -0.333 | 12/20 |
| 5-one | 5.602/5.516 | 8.662/6.955 | 117.160/110.783 | +0.054 | 10/20 |
| 5-small | 3.052/3.080 | 3.824/3.745 | 58.512/59.584 | +0.055 | 8/20 |
| one / pooled | 5.688/5.813 | 9.030/8.624 | 587.786/598.437 | +0.161 | 44/100 |
| small / pooled | 3.152/3.196 | 7.426/6.946 | 489.436/533.643 | +0.075 | 45/100 |

To check order sensitivity, each consecutive pair of opposite-order
comparisons within a run contributes one block. Its change is half the
difference between the candidate and baseline sums of both launch
times. The table gives the median across those 50 blocks and the number
of faster pairs out of 50 for each launch order. All values describe
this host and these executions; none establish a causal explanation
for an order difference.

| Control | CPU p50 ms, B/A | A faster when A first | A faster when B first | Balanced block A−B ms |
| --- | ---: | ---: | ---: | ---: |
| one | 5.471/5.571 | 27/50 | 17/50 | +0.180 |
| small | 2.957/2.978 | 33/50 | 12/50 | +0.006 |

For the four-update control the primary median rose by 1.012 ms, yet
the additional pooled median difference was only 0.045 ms (unrounded
inputs). The order-balanced block median change was +0.006 ms. Its
pooled p95 improved, but the maximum wall time was 139.408 ms after
versus 85.002 ms before, and the candidate used 9.0% more total CPU.
The middle control block contains the largest outliers on both sides.

The single-file primary comparison split evenly and had a lower
candidate median but a higher p95 and higher CPU. In the 100 additional
pairs, its p50 rose from 5.688 to 5.813 ms and its p95 fell from 9.030
to 8.624 ms. The order-balanced median change remained positive at
+0.180 ms.

## Direct reconstruction results

[All direct samples](benchmark-evidence/npm-specialized-direct.json.gz).
Each observation is a child-process mean, in **microseconds** this
time. The p95 is the maximum of twelve means. There were 12,696 timed
calls and 72 untimed warm calls; these do not count as 12,696 independent
trials. See the method below for what was and was not timed.

| Shape | Calls/child | p50 µs, B/A | p95 µs, B/A | Median paired A−B µs | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1+2+1 | 512 | 18.512/17.866 | 71.199/30.839 | -0.306 | 6/12 |
| 1 × 512 | 16 | 580.103/642.611 | 729.052/852.931 | +52.571 | 3/12 |
| 2 × 256 | 1 | 116160.519/887.698 | 279456.476/1226.810 | -115340.881 | 12/12 |

The direct four-update comparison split evenly and had a slightly
lower candidate median. This does not explain the primary CLI difference:
the observations and the timing boundaries differ.

The one-manifest direct median rose by 10.8%, with only 3/12 faster
pairs. The successful one-manifest path returns before entering the
new short-group or multi-file replay logic. Its source predicate and
matcher are unchanged. That alone does **not** guarantee identical
generated code or timings, nor establish the cause of the difference.
The multi-manifest gain is supported here; a blanket latency improvement
for all npm patches is not.

## Production change and checks

All 672 primary and control CLI patches and 32 plan outputs matched
the same per-shape digests as both previous experiments. The direct
experiment adds six CLI plan checks and six patch checks. All plan rows
and checked paths agree with the independently generated manifest
inputs. Each emitted patch and direct result also matched all predicted
file bytes, including line endings and unrelated fields.

The new dispatch uses the non-empty range 1–5 to route short groups
straight to the sequential specialization used by intermediate observers.
They do not first test for zero and then for a separate cutoff inside the
editor. Empty groups still return the same diagnostic. The one-manifest
predicate, cross-file checks, normal per-update transform, observer
behavior and eligibility rules for the large-file path are unchanged
from the cutoff alternative. The threshold is still a heuristic.

Production source is `28b70d11`, with the separate measurement helpers
at `bd56d692`. The old executable is the original `2de7f553` build. Its
direct measurement checkout `02f69b91` differs from that baseline only
by the same [example](../examples/npm_replay_cost.rs) added to the
candidate. Between the two example builds, the only source difference
under `src`, `examples` and the Cargo manifests and lock is
`src/publish.rs`.

The candidate passed formatting, five Python driver tests, 24 positive
Nextest cases across six binaries and all-target, all-feature Clippy
with warnings denied. The positive selection omitted 628 other tests
in those binaries. This is not a full-project test result.
[Commands, tool versions and selected validation log lines](benchmark-evidence/npm-specialized-validation.json).

The release settings, original driver, measurements and statistics for
the fresh CLI follow the [cutoff instructions](npm-multifile-cutoff.md).
The CLI copies and the direct executables use the same temporary
filesystem and file modes and were hash checked before and after. This
is an offline synthetic experiment on one Linux host, not a test of
publication, a real package manager or overall project performance.

## Separating the reconstruction stage

Build the identical example in each checkout with the same official
release settings. To repeat from the original baseline, copy only the
example into that checkout before building it. Run the driver from
the checkout containing the measurement scripts.

```sh
cargo build --release --locked --offline --example npm_replay_cost

python3 -B scripts/paired_npm_replay.py \
  --before-cli "$BASELINE_BINARY" --after-cli "$CANDIDATE_BINARY" \
  --before-probe "$BASELINE_EXAMPLE" --after-probe "$CANDIDATE_EXAMPLE" \
  --rounds 12 > direct.json
```

The [driver](../scripts/paired_npm_replay.py) obtains the real CLI
plans and patches, verifies exact equality, and carries the jobs' updates
in observed canonical order into the two examples. Each child decodes
its input and checks one warm result. It then times only calls to the
production `publish::reconstruct_with` with `Instant` and compiler
barriers. The returned file map is independently checked after **every**
call, outside the interval. This excludes process launch, stdin parsing,
dependency discovery, planning, drop of the returned file map, output
serialization and external work. It includes internal scratch allocations
and timing overhead. The warm result and every raw call duration are
returned to the driver, which also checks the expected bytes.

Trials alternate execution order across twelve fresh process pairs per
shape. Each process contributes **one** observation: the arithmetic mean
of its inner calls. The direct table reports medians, paired differences
and nearest-rank p95 (the maximum of those twelve means). Inner calls
are repeated work, not independent replicates. Direct results are in
microseconds, not the milliseconds used by the end-to-end CLI. Subtracting
one table's medians from the other's would not isolate startup costs.

## Independent direct-only repeat

The initial one-file direct median was 10.8% higher in twelve paired
observations. To see whether that held, the same four executable
copies were used in a new quiet window without a rebuild. Only the
two controls were repeated. The original measurements above remain
separate and are not included in these aggregates.

Each of five blocks ran both controls, alternating which shape ran
first. Within a block, 20 fresh process pairs per shape alternate the
execution order. One child mean per side and pair remains the unit
of analysis; nearest-rank p95 is the 19th or 95th ordered mean. The
repeat checked 105,600 timed results and 400 warm results, plus 20
additional plans and 20 additional CLI patches. All trial, expected
file, snapshot, plan and patch identities matched the initial run.

[Raw repeat](benchmark-evidence/npm-specialized-direct-controls.json.gz)
and [checked totals and order diagnostics](benchmark-evidence/npm-specialized-direct-controls-evidence.json).

| Run | p50 µs, B/A | p95 µs, B/A | Median paired A−B µs | Faster pairs |
| --- | ---: | ---: | ---: | ---: |
| 1-small | 20.477/19.962 | 30.815/26.096 | -0.635 | 11/20 |
| 1-one | 721.036/673.675 | 920.704/1397.138 | +11.344 | 9/20 |
| 2-one | 636.909/644.656 | 971.665/743.722 | +33.482 | 8/20 |
| 2-small | 21.258/19.179 | 26.239/24.815 | -2.134 | 15/20 |
| 3-small | 22.828/21.828 | 38.633/37.870 | +0.040 | 10/20 |
| 3-one | 673.429/631.121 | 1046.708/1045.335 | +15.494 | 10/20 |
| 4-one | 650.067/694.234 | 836.956/817.237 | -10.300 | 10/20 |
| 4-small | 19.728/21.801 | 22.914/25.176 | +1.322 | 6/20 |
| 5-small | 21.236/21.215 | 27.011/27.087 | +0.158 | 10/20 |
| 5-one | 804.935/768.510 | 1172.233/1072.324 | -17.753 | 11/20 |
| small / pooled | 20.856/20.805 | 30.815/27.087 | -0.310 | 52/100 |
| one / pooled | 703.009/695.870 | 1099.345/1217.353 | +4.669 | 48/100 |

The earlier **10.8% one-file median increase did not reproduce**.
The pooled median was now 1.0% lower, but the candidate won 48/100
pairs, with a +4.669 µs median paired change. Its pooled p95 rose
from 1,099.345 to 1,217.353 µs even though it was lower in four of the
five individual runs. Retaining the first run matters here. The median
change across the 50 opposite-order two-pair blocks was −18.904 µs,
with 30/50 blocks favoring the candidate. These different summaries
do not establish a consistent speedup or a no-regression bound.

For four edits, the pooled direct median changed from 20.856 to
20.805 µs, p95 decreased, and 52/100 pairs were faster. The balanced
block median change was −0.017 µs, with 25/50 blocks faster. These are
new direct trials only: no CLI latency or multi-file result above has
been replaced or reweighted.

To repeat with the same CLI and example paths as above:

```sh
PYTHONPATH=scripts python3 -B - "$BASELINE_BINARY" "$CANDIDATE_BINARY" \
  "$BASELINE_EXAMPLE" "$CANDIDATE_EXAMPLE" > direct-controls.json <<'PY'
import json
from pathlib import Path
import sys
from paired_npm_replay import case, executable, verify_executable

sides = ("before", "after")
cli, probes = ({side: executable(Path(path)) for side, path in zip(sides, paths, strict=True)}
               for paths in (sys.argv[1:3], sys.argv[3:5]))
identities = {kind: {side: item[1] for side, item in builds.items()}
              for kind, builds in (("cli", cli), ("probe", probes))}
assert all(pair["before"] != pair["after"] for pair in identities.values())
names = ("small", "one")
runs = []
for block in range(5):
    for name in names[::(-1 if block % 2 else 1)]:
        offset = (names.index(name) + block) % 2
        trial = case(cli, probes, name, 20, offset)
        runs.append(dict(block=block + 1, name=name, offset=offset, trial=trial))
for builds in (cli, probes):
    for binary, _, version in builds.values():
        verify_executable(binary, version)
print(json.dumps(dict(schema=1, scope="direct_npm_controls", binary_sha256=identities,
                      rounds=20, runs=runs), sort_keys=True))
PY
```
