# Native multi-file npm patch replay

This experiment compares two native builds, not Renovate vs Renovo. It
does not include lock generation, package installs, CI, network calls,
workspace ownership decisions or repository publication.

## Native patch results

In the two-manifest case (256 updates each), the patch median went
from 144.595 to 8.608 ms, with a lower wall time in all eight pairs.
The eight-manifest and uneven cases also improved in every pair. This
does **not** hold across all shapes. With 32 files the median was lower
but the maximum increased to 115.333 ms, and total CPU was nearly
unchanged. The four-update case had a higher median (3.674 to 4.601 ms)
and higher total CPU. These two observations motivated the separate run below.
No samples were dropped.

Each paired metric lists **before/after** (B/A) for the same offline
`patch weekly` input. The ratio is the before median divided by the
after median. Faster pairs count the eight repeated pairs where the
candidate had lower wall time. The first pair is separate. Before and
after plans matched byte-for-byte per shape. All 18 patch outputs per
shape matched byte-for-byte (108 total); each decoded patch also matched
independently constructed manifest bytes. [Raw paired observations](benchmark-evidence/npm-multifile-patch.json.gz)

| Shape | First ms, B/A | p50 ms, B/A | p95 ms, B/A | CPU ms total, B/A | RSS peak KiB, B/A | p50 B/A | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 × 512 | 5.785/8.164 | 7.205/6.621 | 9.595/9.488 | 53.970/53.734 | 20812/20812 | 1.09× | 4/8 |
| 2 × 256 | 264.068/12.350 | 144.595/8.608 | 305.802/59.182 | 1229.753/115.214 | 20812/20812 | 16.80× | 8/8 |
| 8 × 64 | 41.414/8.637 | 50.795/7.372 | 63.217/18.513 | 392.213/65.411 | 20940/20940 | 6.89× | 8/8 |
| 32 × 16 | 15.895/6.040 | 24.008/15.806 | 82.398/115.333 | 247.342/247.482 | 20940/20940 | 1.52× | 6/8 |
| 1+255+255+1 | 123.929/7.216 | 123.115/8.119 | 133.144/12.518 | 979.697/67.829 | 20940/20940 | 15.16× | 8/8 |
| 1+2+1 | 3.076/3.012 | 3.674/4.601 | 6.371/6.111 | 29.856/32.882 | 20940/20940 | 0.80× | 2/8 |

The no-op launcher high-water mark was 20,556 KiB. The child peaks
sit close to that floor; the table does not establish a memory saving.

## Twenty-pair repeat, same artifacts

The repeat kept all six shapes and both read-only binary copies. The
driver, inputs, full plan hashes and full patch hashes matched the initial
run. This adds 12 plan outputs and 252 patch outputs. They are separate
observations, not a replacement for the first eight pairs. Run the same
patch command below with `--rounds 20`. Each shape again has one first
pair and now 20 repeated pairs; p95 is the 19th of 20 sorted times.
The no-op launcher peak was 20,560 KiB.
[Raw repeat](benchmark-evidence/npm-multifile-patch-followup.json.gz)
and [cross-run checks](benchmark-evidence/npm-multifile-patch-followup-evidence.json).

| Shape | First ms, B/A | p50 ms, B/A | p95 ms, B/A | CPU ms total, B/A | RSS peak KiB, B/A | p50 B/A | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 × 512 | 10.279/19.898 | 8.727/11.577 | 18.067/21.792 | 204.427/222.214 | 20816/20816 | 0.75× | 6/20 |
| 2 × 256 | 189.031/8.171 | 136.647/8.267 | 166.759/13.705 | 2779.065/179.336 | 20944/20944 | 16.53× | 20/20 |
| 8 × 64 | 40.104/7.291 | 39.313/7.615 | 58.325/10.011 | 868.916/151.055 | 20944/20944 | 5.16× | 20/20 |
| 32 × 16 | 26.857/7.656 | 17.494/8.099 | 24.948/12.303 | 362.647/162.347 | 20944/20944 | 2.16× | 20/20 |
| 1+255+255+1 | 128.934/11.440 | 138.293/7.005 | 182.978/15.470 | 2813.292/198.280 | 21072/21072 | 19.74× | 20/20 |
| 1+2+1 | 3.564/5.245 | 3.708/4.676 | 10.010/13.087 | 106.939/103.660 | 21072/21072 | 0.79× | 7/20 |

All 80 repeated pairs for 512 updates across **multiple** files favored
the candidate, including 32 × 16. That shape's higher initial maximum
and nearly unchanged total CPU did not repeat. The small case still had
a higher patch median and won only 7/20 pairs despite lower total CPU.
The one-file control was slower in 14/20 pairs and took 8.7% more total
CPU, unlike its even split and nearly flat CPU in the first recording.

For the one-file and small cases the median **within-pair** wall changes
(after minus before) were +0.593 ms and +0.182 ms, respectively. These
are different statistics from subtracting the two per-build medians.
The experiment supports a gain for the large multi-file cases only; it
does not identify the cause of either unfavorable comparison or establish
a no-regression bound for either control.

## Implementation and validation

The local baseline `2de7f553` is the direct parent of `793b9efa`
(see the [source, driver and binary identities](benchmark-evidence/npm-multifile-patch-evidence.json)).
The only production change is [src/publish.rs](../src/publish.rs).
Both builds use official stable Rust and Cargo 1.101.0 on Linux x86-64,
three build jobs, mold 3.1.0, no incremental compilation, no path
remapping and no release profile override; checkout paths differ.
Both verified executable copies used the same temporary filesystem,
filename and read-only mode. Their hashes were rechecked after both
runs. Other project workers paused during measurement.
With the toolchain and dependencies available locally:

```sh
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3
export RUSTFLAGS='-C link-arg=-fuse-ld=mold'
cargo build --release --locked --offline --bin renovo \
  --example group_benchmark --example provider_action_history --example provider_memory
```

Candidate fmt passed; the two driver tests and 23 selected Nextest
cases across six binaries passed. The other 628 tests in those binaries
were not run by that selection. Whole-workspace, all-feature, all-target
Clippy with warnings denied passed. See the [selected exact log lines and
source log digests](benchmark-evidence/npm-multifile-patch-validation.json).

A dry run already checks adjacent edits by file. The normal patch and
validation path used a direct batch only for a group that changed one
manifest. An update group spanning two large independent manifests
instead parsed the complete manifest once for each dependency. The new
path retains the cross-file checks and visits a complete file chunk only
if the input is already ordered by path. The same npm literal matcher
must validate every update and the exact source bytes before the chunk
can be used. There is one scan per eligible chunk rather than one per
update; this is not a claim of linear complexity, since token checking
and the name index still have their own costs.

No file or update is reordered. If the group was supplied out of order,
an ordinary batch cannot fully account for a file, or an intermediate
observer is present, ordered replay remains authoritative. In particular,
a missed batch is not a new success or rejection: the legacy replay
still returns the first original diagnostic on an invalid proposal.
The direct single-file fast path and worktree, lock and publication
contracts are not extended.

## Patch inputs and measurement

The Linux driver invokes the real CLI on deterministic offline snapshots.
Each multi-file group repeats dependency names across files and alternates
LF and CRLF. The 512-update cases include descending declaration order,
mixed exact/caret/tilde labels, aliases, dependencies and devDependencies.
Every file includes an unchanged version string outside those fields.
The driver checks all planned update identities and checked paths, exact
serialized plan equality, independently expected complete file bytes for
every patch, and exact serialized patch equality across all repetitions.
The one-file shape exercises the pre-existing one-manifest fast path.
The uneven shape includes a singleton at each end. Compare the builds
**within** each row: even with 512 updates the number of unique package
names and the catalog size vary across shapes.

| Updates per manifest | Snapshot bytes | Source manifest bytes | Alias updates |
| --- | ---: | ---: | ---: |
| 1 × 512 | 38,882 | 16,733 | 102 |
| 2 × 256 | 29,855 | 17,113 | 102 |
| 8 × 64 | 23,619 | 17,810 | 96 |
| 32 × 16 | 26,617 | 21,180 | 96 |
| 1+255+255+1 | 30,213 | 17,391 | 102 |
| 1+2+1 | 886 | 536 | 0 |

```sh
python3 -B scripts/paired_npm_multifile.py --before "$BASELINE_BINARY" \
  --after "$CANDIDATE_BINARY" --rounds 8 > comparison.json
```

Both sides use identical frozen input for each shape. Input generation,
binary hashing, private directory creation, plan checks, comparison and
parent-side summary generation are outside the timed interval. Each
timed patch starts a new process, reads stdin, plans the update group,
reconstructs replacement bytes, and writes stdout. The parent drains the
pipe and waits for the child. Each pair alternates execution order;
the first patch on each side is reported separately, after an untimed
plan has already run on that build. Repetitions use fresh CLI processes,
not a resident worker. No kernel file cache reset is attempted.

The elapsed p50 is a median, and p95 uses nearest rank; with eight
repeats p95 is the slowest repetition. CPU is the sum of the child's
user and system time over the repeated launches. The wait4 high-water
RSS may include a launcher floor, reported separately; it is not a
time-integrated memory estimate. These measurements concern a local
single task shape, not a general speed or memory guarantee.

## Separate large-plan control

The existing four-way planner workload uses sparse, dense, mixed
colocated and mixed separated snapshots of 4,096 updates each. It is an
unchanged-path control: `plan` does not call the patch path optimized
here. Its first positional argument is not used in focus mode.

```sh
python3 -B scripts/paired_planner_performance.py . \
  --baseline "$BASELINE_BINARY" --candidate "$CANDIDATE_BINARY" \
  --baseline-digest "$BASELINE_SHA256" --candidate-digest "$CANDIDATE_SHA256" \
  --focus-large-four --rounds 12 > plan-control.json
```

Each side of a pair starts four processes concurrently; sides alternate
priority over twelve pairs. Throughput divides 48 plans by the sum of
the twelve batch spans, not by the sum of the individual latencies.
CPU time sums individual process costs; elapsed p50/p95 are over all
48 child latencies per build. The experiment makes no claim about a
speedup in planner logic.

All four fixture input and report digests match the [earlier fixed
set](benchmark-evidence/npm-range-batch-broad-guard.unsampled.json.gz).
All 96 actual report hashes matched; each side returned 80,725,260
bytes. [Raw per-round control](benchmark-evidence/npm-multifile-plan-control.json.gz)

| Four concurrent plans | Before | After |
| --- | ---: | ---: |
| Plans/s | 58.324 | 57.899 |
| Total CPU s | 2.6681 | 2.5951 |
| Median child ms | 55.306 | 50.255 |
| p95 child ms | 121.302 | 114.159 |
| Peak child RSS KiB | 13,548 | 13,764 |

Throughput was 0.73% lower while CPU and child median were lower.
This short concurrent comparison does not establish a throughput gain
or a no-regression bound. It is distinct from the multi-file patch
measurement above.
