# Small-group control for native npm patch replay

The [first experiment](npm-multifile-performance.md) showed a clear
gain on large groups spanning multiple manifests, but the four-update
case was slower by median twice and the one-manifest control was slower
in its twenty-pair repeat. Those results and their raw data are retained.
This experiment compares a **new** candidate (`f51e17ab`) with the same
pre-change build (`2de7f553`). It is not a head-to-head timing against
the first candidate and does not establish which machine-level effect
caused the earlier differences.

## Results: where the change helped

Across the four **multi-manifest** shapes with 512 updates, the
candidate was faster in 79 of 80 repeated pairs. The largest observed
median ratio was 19.94× for two manifests of 256 updates each. The
32-file case improved in 19 of 20 pairs. These are native-only,
offline CLI patch results, not overall workflow or upstream ratios.

The two controls showed higher medians in the primary run. The extra
100 pairs per control below show little net change for one file and
a remaining small-case penalty. **This is not a no-regression result.**

B/A is baseline/candidate. Each row excludes its separately reported
first pair from medians, nearest-rank p95, CPU sums and win counts.
[Primary raw data](benchmark-evidence/npm-cutoff-primary.json.gz) and
[verified input, output, executable and timing identities](benchmark-evidence/npm-cutoff-evidence.json).

| Shape | First ms, B/A | p50 ms, B/A | p95 ms, B/A | CPU ms total, B/A | RSS peak KiB, B/A | p50 B/A | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 × 512 | 33.227/43.304 | 6.002/6.275 | 22.453/17.796 | 154.008/165.841 | 20688/20688 | 0.96× | 12/20 |
| 2 × 256 | 98.686/9.749 | 118.576/5.946 | 162.510/16.304 | 2466.128/151.736 | 20816/20816 | 19.94× | 20/20 |
| 8 × 64 | 44.946/5.699 | 34.910/6.742 | 44.033/9.244 | 717.165/129.533 | 20944/20944 | 5.18× | 20/20 |
| 32 × 16 | 12.067/6.146 | 14.101/6.397 | 17.181/7.834 | 287.118/127.931 | 20944/20944 | 2.20× | 19/20 |
| 1+255+255+1 | 108.273/7.318 | 110.062/6.160 | 126.045/8.043 | 2243.089/120.579 | 20944/20944 | 17.87× | 20/20 |
| 1+2+1 | 2.581/2.581 | 3.758/4.045 | 4.997/8.951 | 70.110/88.638 | 20944/20944 | 0.93× | 10/20 |

## Additional controls

`one` is the existing one-manifest batch of 512 updates. `small` is four
updates split 1+2+1. Rows are in run order. Pooled rows include the
100 repeated pairs from the five control runs of that shape, not the
20 primary pairs. [All ten control runs, one exact JSON record per
line](benchmark-evidence/npm-cutoff-controls.jsonl.gz) include every
first pair. All 672 patch outputs and 32 corresponding plan outputs
across both tables matched the previous experiments' per-shape hashes.
The driver also checked complete predicted file bytes, job identities
and checked paths, not only cross-build agreement.

| Case / run | p50 ms, B/A | p95 ms, B/A | CPU ms total, B/A | Median paired A−B ms | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1-one | 6.730/6.136 | 9.419/8.102 | 130.300/124.415 | -0.203 | 12/20 |
| 1-small | 3.309/3.677 | 5.074/5.071 | 64.816/73.665 | +0.200 | 8/20 |
| 2-small | 3.109/3.475 | 4.098/4.102 | 60.704/64.411 | +0.163 | 9/20 |
| 2-one | 5.953/5.860 | 8.950/7.392 | 126.535/121.250 | -0.134 | 13/20 |
| 3-one | 6.169/6.089 | 8.214/7.792 | 123.654/122.159 | -0.180 | 11/20 |
| 3-small | 3.324/3.531 | 11.462/8.196 | 92.499/81.907 | +0.041 | 8/20 |
| 4-small | 3.408/3.672 | 10.158/4.947 | 92.396/71.007 | +0.389 | 7/20 |
| 4-one | 6.990/6.892 | 9.896/10.950 | 139.065/136.565 | -0.560 | 11/20 |
| 5-one | 6.169/6.365 | 7.630/8.859 | 121.169/126.716 | +0.372 | 8/20 |
| 5-small | 4.035/3.900 | 13.667/15.641 | 166.295/159.210 | +0.538 | 7/20 |
| one / pooled | 6.289/6.302 | 9.419/9.334 | 640.723/631.105 | -0.103 | 55/100 |
| small / pooled | 3.408/3.672 | 10.871/14.173 | 476.710/450.200 | +0.334 | 39/100 |

The one-file control had a 0.013 ms increase in the pooled median,
a −0.103 ms median within-pair change and 55/100 faster pairs. This
is a much smaller observed median difference than in the previous
experiment, but the runs took place at different times.

For four updates the pooled median rose from 3.408 to 3.672 ms; p95
rose from 10.871 to 14.173 ms. Total CPU was 5.6% lower, but median
CPU per launch was **higher** (3.130 to 3.385 ms). The baseline's
88.365 ms maximum and the candidate's 47.898 ms maximum make total time
alone a poor description. No observations were removed.

Launch order matters descriptively. Alternating pairs make the first
executable in each repeated pair the one run last in the preceding pair.
The four-update candidate was faster in 33/50 candidate-first pairs
but only 6/50 baseline-first pairs. For an additional order-balanced
check, take each two consecutive opposite-order pairs within a run,
then compute half the difference of the two builds' summed wall times.
The median of the 50 block differences was +0.191 ms for four updates
and −0.009 ms for one file. These are post-measurement diagnostics,
not an attribution of the penalty to startup, cache effects, or the
editor. A direct replay measurement would need to exclude CLI startup.

## What changed

The established direct one-manifest check and ordered edit loop body
match the pre-change code. The npm matcher itself already checks that
every update belongs to the file. There is no need to compare the last
path separately on that common path.

Only after the direct path declines, and with all existing cross-file
checks still required, does the new path consider batching. Groups with
fewer than six edits skip both the path ordering check and partitioning.
For a group already ordered by file, a run must contain at least three
edits before attempting a per-manifest batch: a two-edit run would save
only one scan at the cost of a per-file index. The cutoffs are conservative
heuristics, not estimated break-even points. Unsorted groups, intermediate
observers and non-batched runs use the original ordered loop.

The production diff from the baseline is confined to `src/publish.rs`.
The official compiler, lock, optimization profile, build arguments, driver
and synthetic workload are unchanged. The 24 selected tests across six
binaries passed, including the sequential/batched boundaries 1+2+1,
3+2, 2+2+2, 2+3+1 and 3+3. Another 628 tests in those binaries were not
selected. Formatting, the two driver tests and all-target, all-feature
Clippy with warnings denied passed. [Commands and selected exact validation
log lines](benchmark-evidence/npm-cutoff-validation.json).

## Measurement

Use the [same release and fixture instructions](npm-multifile-performance.md)
with a pre-change executable and this candidate. Both read-only copies
ran from the same temporary filesystem; hashes were checked before and
after. The other project workers paused for the measurement. Each patch
runs as a new process; each first pair follows separate plan checks, not
a kernel-cache reset. The timings include CLI process startup and output,
not a package manager, external checkout, CI or remote publication.

```sh
run() {
  python3 -B scripts/paired_npm_multifile.py \
    --before "$BASELINE_BINARY" --after "$CANDIDATE_BINARY" --rounds 20 "$@"
}
run > primary.json
for n in 1 2 3 4 5; do
  if [ "$((n % 2))" -eq 1 ]; then
    shapes="one small"
  else
    shapes="small one"
  fi
  for shape in $shapes; do run --case "$shape" > "$n-$shape.json"; done
done
```

The primary run covers all six shapes. Each additional invocation checks
just the existing one-manifest or four-update control. Their order
alternates across five blocks. Every invocation uses 20 repeated pairs
balanced across execution orders plus a first pair, reported separately.
The five-block aggregate is computed from 100 repeated pairs per control;
it does not include the primary run or average the five medians. The
paired delta takes the median of candidate minus baseline elapsed time
within each pair. This need not equal the difference of the two medians.
CPU sums child user and system times over repeated launches. p95 is
nearest rank: 19th of 20, or 95th of 100. Child high-water RSS includes
a possible launcher floor and does not measure memory residence.
