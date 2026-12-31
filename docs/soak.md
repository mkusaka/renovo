# Repeated public shadow replay

On Linux, supply a trusted executable and the exported 16-pair public
shadow corpus. Use the following command from the repository root.

```sh
python3 -B scripts/public_shadow_soak.py "$PUBLIC_SHADOW" --binary "$RENOVO"
```

The default is 30 sequential passes, paced at least 20 seconds apart
with a final interval. A slow pass can extend the run. Choose up to 1,440
passes at intervals between 1 and 60 seconds. For example, 240 passes at
15-second intervals cover at least one hour (3,840 case comparisons):

```sh
python3 -B scripts/public_shadow_soak.py "$PUBLIC_SHADOW" --binary "$RENOVO" \
  --passes 240 --interval-seconds 15 --max-parent-rss-kib 65536
```

The optional parent budget above is an example for the public rehearsal;
set a reviewed budget independently for the intended workload. It checks
both sampled `VmRSS` and the Linux process-lifetime `VmHWM` peak before
replay and at pass boundaries. This is a measurement gate, not a
hard runtime memory limit or a combined parent-and-child RSS value.
Per-planner limits come from the normal shadow audit. Set `TMPDIR` to a
trusted temporary volume with enough free space if the default is
constrained.

The check uses the approved corpus digest and its example budgets. Each
pass verifies the executable identity, confirms the corpus before and
after replay, checks the normalized reference and compares exact report
hashes against the first pass. Both pinned inputs are rechecked after
the final paced interval. At the start, every pass boundary and
completion, the single-process driver must have no direct children;
the check detects both running and exited children without reaping them.
Descriptor counts must not drift. The summary includes parent peak RSS,
the optional parent limit and zero remaining direct children alongside
the existing aggregate counts, elapsed time and RSS observations.
A failed run emits a generic diagnostic and no success summary.

The 600-second local trial used binary SHA-256
`489d3fa17d882e70fc18f6c5fc0e2b19ea4c511ef3e6d68fbb99fd902e3291df`
and public corpus commitment
`1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be`.
It completed 480 audits with zero descriptor drift from four open
descriptors. Peak child RSS and peak no-op launcher RSS both reached
19,636 KiB. The median of case medians was 2.112 ms and the slowest case
median was 697.513 ms. This was a local fixture rehearsal and supplies
no deployment approval or persistent worker memory claim.

A subsequent local Debian 13 x86-64 rehearsal used the independently
built stable-Rust candidate with executable SHA-256
`3aee7324755dc0650eb8104d73a93108ce7f4f68dff76327e2974366f6f8e226`
and the same public corpus commitment. Three passes at one-second
intervals completed 48 case comparisons in 3.549 seconds, with parent
and child peak RSS of 19,800 KiB, zero descriptor drift and no remaining
direct children. A deliberately invalid one-KiB parent budget failed
with exit code 1 and no success report. Both runs used a shared
development host, so these timings are not a dedicated regression
benchmark or production approval.

The same fixed release build and public corpus also passed the mixed
four-process replay: all 16 cases in four batches, maximum individual
peak RSS 12,544 KiB, maximum sum of the four individual peaks 49,664 KiB,
and slowest concurrent duration 34.782 ms. The optional overlap sampler
reported zero complete sweeps, so this run does not supply a
simultaneously observed four-process RSS or PSS sum.

### Additional CI-equivalent baseline gates

On the same shared Debian 13 development host and fixed release binary
(`3aee7324755dc0650eb8104d73a93108ce7f4f68dff76327e2974366f6f8e226`),
the following standalone CI gates all returned zero. The nine retained
synthetic shadow pairs had zero differences and warnings; maximum child
peak RSS was 19,712 KiB and the largest case median was 22.869 ms.
These are not isolated production measurements.

| Synthetic scale case | Peak RSS (KiB) | Median (ms) |
| --- | ---: | ---: |
| 4,096 separate jobs / updates | 28,356 | 56.046 |
| One dense job / 4,096 updates | 28,656 | 36.304 |
| Three workspaces / 3,072 jobs / 1,024 members per owner | 30,960 | 101.603 |
| 4,096 policy rules | 21,304 | 36.171 |
| 4,096 policy-rule updates in two groups | 25,964 | 85.252 |

Four concurrent dense/sparse planners stayed below the aggregate
budget: the sum of individual peaks was 49,664 KiB and the slowest
duration 64.588 ms. The 4,096-entry patch had no remaining pending
updates. Both 256-file local Git object formats completed snapshot
and stage checks (maximum observed median 81.544 ms). The measurements
cover the fixed baseline binary, not subsequent Rust changes and
not OCI/cgroup or independent release verification.

### One-hour public replay

The fixed Debian 13 x86-64 stable-Rust release build with executable
SHA-256 `3aee7324755dc0650eb8104d73a93108ce7f4f68dff76327e2974366f6f8e226`
and the same 16-pair corpus commitment
`1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be`
completed 240 passes at 15-second intervals (3,840 case audits, three
executions per audit). The elapsed monotonic time was 3,600.572 seconds,
exit status zero, with zero errors and no exact-report drift. The parent
budget was 65,536 KiB.

| Observation | Result |
| --- | ---: |
| Peak parent RSS/high-water mark | 20,364 KiB |
| Peak child RSS | 20,108 KiB |
| Peak no-op launcher RSS | 20,108 KiB |
| Median of case medians / maximum case median | 5.376 / 279.475 ms |
| Median / maximum complete pass duration | 689.098 / 2,904.599 ms |
| Open descriptors / drift | 4 / 0 |
| Remaining direct children | 0 |

This long run used the earlier driver, which checked both inputs at
each replay boundary; both the executable SHA-256 and the public corpus
commitment were independently rechecked immediately after completion
and matched unchanged. The updated driver now makes those checks within
the final paced interval itself. Its independent three-pass real replay
completed all 48 audits in 3.508 seconds, with parent peak 19,984 KiB,
child peak 19,624 KiB, zero differences, zero warnings, zero descriptor
drift and no remaining direct children. All twelve focused Python tests
passed, including rejection of input drift after the last replay.

The one-hour measurement is a paced rehearsal of individual processes
on a shared development host, not a simultaneous RSS sum, a persistent
service soak, a dedicated comparison of later source revisions or
production shadow approval.
