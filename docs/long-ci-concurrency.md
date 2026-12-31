# Long main validation concurrency and elapsed-cost accounting

## Problem observed before the switch

The existing main-only Reference and preview-candidate workflows use
one branch-scoped concurrency group apiece and cancel currently running
push validation whenever a new main revision arrives. With small
independently checked fast-forwards, this repeatedly interrupted
already-running main Reference comparisons and native candidates. The
independent branch CI still completed, but it did not establish that all
latest-main Reference stages passed. For example, main `362d75d7` was
read back at 16:50:08 UTC and its two long workflows were canceled by the
next main update; main `df37e5c2` was read back at 16:53:35 UTC and its
native pair completed while Reference ran through a real matcher failure.
This failure is separately repaired and verified; cancellation is not
success and an actual red must not be waived.

The following **actual** job log timestamp spans are a before-switch
sample (2026-12-31 UTC). The connector provides job conclusion and raw
log timestamps; it does not expose precise job queued/start/finish
metadata in the compact response. The wait proxy is first log minus
recorded main readback, not exact scheduler queue wait. Active is last
minus first log, not invoiced or rounded billing minutes. Jobs can
execute concurrently; summed active intervals are job-time, not wall
clock. The sample is limited to compare and the two native architecture
build jobs; no extrapolation to other Reference jobs or external
attestation/credentials (conditionally skipped).

| Main SHA / workflow | Job ID | State | First log | Last log | Wait proxy (s) | Active log span (s) |
| --- | --- | --- | --- | --- | ---: | ---: |
| 362d75d7 / Reference #88 | 164113313354 | cancelled compare | 16:51:03.239 | 16:53:44.985 | 55.2 | 161.7 |
| 362d75d7 / candidate #84 | 164113310365 | cancelled x64 | 16:50:27.777 | 16:53:49.656 | 19.8 | 201.9 |
| 362d75d7 / candidate #84 | 164113310764 | cancelled ARM | 16:51:08.134 | 16:53:47.780 | 60.1 | 159.6 |
| df37e5c2 / Reference #90 | 164115007430 | completed compare failure | 16:53:51.734 | 17:04:23.158 | 16.7 | 631.4 |
| df37e5c2 / candidate #86 | 164115032559 | completed x64 success | 16:53:55.973 | 17:01:07.613 | 21.0 | 431.6 |
| df37e5c2 / candidate #86 | 164115033150 | completed ARM success | 16:53:57.518 | 16:58:48.326 | 22.5 | 290.8 |

The canceled three-job sample consumed about 523.3 log-active
job-seconds (8.7 job-minutes) without terminal successful validation.
The completed three-job sample consumed about 1353.9 log-active
job-seconds (22.6 job-minutes), delivering both native successes and
one actual detected Reference failure. These are not comparable full
workload/billing totals: canceled workloads were truncated and the
Reference result was red. Keep them as separate observed accounting,
not an invented cost saving or estimate of the lost work's finish time.

## Proposed policy and unchanged boundaries

Set `cancel-in-progress: false` on the two long workflow groups only.
Keep their exact existing concurrency group expressions, runners,
architecture matrix, job count, timeouts, permissions, artifact and
signing conditions, action pins, workflow triggers and every check.
The fast CI remains unchanged. The GitHub default permits one running
and one pending run per group, and replaces an older pending run with
the newest; this change does not enable an expanded queue, increase
simultaneous runners, or change any repository billing setting.
See [official workflow concurrency semantics](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency).

Expected tradeoff: the running exact SHA finishes even after a new
push. The latest pending SHA then receives its independent full
validation; an intermediate pending SHA may be canceled. The latest
can wait for the remainder of the older running job, so measured
queue wait may grow. A completed run may use more execution time than
a canceled run, while avoiding repeated truncated attempts and
preserving useful terminal evidence. No numeric after-switch saving,
actual application billing cost, or new success evidence is claimed
before it is observed. The actual latest-main SHA must still be
checked to terminal results, rather than attributing the older
successful run to it. If an actual red appears, normal main progress
must stop for a validated repair before resuming.

## After-switch observation, initial queue/running boundary (in progress)

Main was read back at exact
`ab47be8ee85fcfbf520ed1ee6244d6699b83a9f3dd30077b52498132c6bc3c93`
on 2026-12-31 at 17:29:46 UTC. At 17:30:12 UTC (26 seconds
after readback), the connector first returned all three new main runs
**queued**: [CI #247](https://github.com/mkusaka/renovo/actions/runs/53008685444),
[native #87](https://github.com/mkusaka/renovo/actions/runs/53008685422),
[Reference #92](https://github.com/mkusaka/renovo/actions/runs/53008685397).
By 17:30:39 UTC (53 seconds after readback), Reference compare job
164132787070 was actually `in_progress` at its Rust release build step,
while Reference verify/coverage/fuzz, native x86-64/ARM and fast CI
SCM/test were still observed queued. The external upstream step was
conditionally skipped. These are observation bounds, not exact
scheduler queue/start metadata; the compare run cannot be described
as queued without a runner once its build is observed running.

The first independently prepared follow-up feature branch
`cf04390d48473802bbb60176a2714fd687ab8c1bf54293a8e8046a70f0103041`
[CI #248](https://github.com/mkusaka/renovo/actions/runs/53008721668)
was also observed queued at 17:30:39. A branch CI trigger is not a
new main push and does not establish a running-vs-pending transition
for the long-main concurrency groups. A separate second candidate
was prepared, with further independent branch triggers limited to
at most two active candidates. This controls avoidable workload by
orchestration discipline, not changing runner configuration or job
permissions. The actual after-switch overlap, older job completion,
latest pending job behavior and terminal log spans will be recorded
when independently observed. No after-switch numeric cost reduction
or actual invoice claim is made yet.

[Raw observed after-switch status timeline](recovery-evidence/long-ci-after-observations.json).

### First after-switch terminal sample (same limited three-job accounting)

All three previously sampled job kinds have now actually completed at
ab47 (2026-12-31 UTC), while the full Reference workflow additionally
retained its required verify/coverage/fuzz jobs. The last status check
at 17:41:02 observed compare, verify and coverage success, fuzz still
in progress. Both native architecture builds completed, and protected
external review/attest/verification jobs were conditionally skipped.
No production deployment or external signatures are asserted.

| Main SHA / workflow | Job ID | State | First log | Last log | Wait proxy (s) | Active log span (s) |
| --- | --- | --- | --- | --- | ---: | ---: |
| ab47be8 / Reference #92 | 164132787070 | completed compare success | 17:30:18.266 | 17:40:58.226 | 32.266 | 639.960 |
| ab47be8 / native #87 | 164132787150 | completed x64 success | 17:31:46.389 | 17:39:45.093 | 120.389 | 478.704 |
| ab47be8 / native #87 | 164132787525 | completed ARM success | 17:31:10.557 | 17:37:49.004 | 84.557 | 398.447 |

This after-switch sample used **1,517.111 observed log-active job-seconds
(25.285 job-minutes)** and delivered all three terminal successes. The
before-switch canceled sample used 523.3 job-seconds without terminal
successful results, and the before-switch completed sample 1,353.9
job-seconds with two successful native jobs and an actual compare red.
The first observed after sample has a larger measured active total than
both earlier samples, which is expected against truncated and
workload-different runs. It is not a measured monetary saving. Runner
environment and queue load differ; the compare now has two added Elm
identity controls. Exact billing duration/rounding, pricing and the
invoice are unknown. The native wait proxies are longer in this after
sample, but these first-log/readback differences include runner-start
variation and are not exact scheduler queue latency. Do not infer a
causal slowdown from this single sample. The intended benefit is to
retain terminal evidence and reduce actual running cancellations,
which still requires an observed overlapping main update.

Actual compare output at 17:40:56.5637190 UTC reported 27/27 public
stages, failures={}, with identical optimized binary/helper digests to
repair #91. The actual repaired matcher controls and Maven POM controls
also match. Both native runs passed 1,757 Rust tests, 34 documented
skips and packaged interrupted-exit72/wrong-pin-refused/restored/source
unchanged/no-retry-rename verification. Raw evidence contains selected
actual log lines and timestamps; no signed/distributed release claim.

### Observed overlap after the first follow-up main update

At 17:42:20 UTC immediately before the next main update, old ab47
Reference #92 already had terminal compare/verify/coverage successes
but fuzz job 164132787453 was actually `in_progress` at its required
synthetic campaign (not merely queued). The independent cf043 repair
feature branch CI #248 was terminal success. Main
`cf04390d48473802bbb60176a2714fd687ab8c1bf54293a8e8046a70f0103041`
was read back at **17:42:31 UTC**.
At 17:43:23–29 UTC the connector showed the **old ab47 Reference #92
still actually running its same fuzz job**, while the new main
[Reference #93](https://github.com/mkusaka/renovo/actions/runs/53010526531)
was explicitly `pending` and its job-list endpoint returned zero jobs.
This is direct observed evidence of retention of a running long workflow
after a new main push, with one explicitly pending latest workflow.
Zero listed jobs while pending is not a measured zero billing duration
or an exact future cancellation guarantee; completion and any pending
coalescing must be observed separately.

The old native #87 already completed before this follow-up, and
new [native #88](https://github.com/mkusaka/renovo/actions/runs/53010526570)
actually began both architecture Clippy jobs, so this update is not an
observation of simultaneous native running/pending transitions.
Old fast CI #247 was actually canceled by its separate unchanged
policy and new [CI #250](https://github.com/mkusaka/renovo/actions/runs/53010526521)
began. The long-policy change does not prevent cancellation in the
unchanged fast CI group. No pending coalescing or old Reference terminal
outcome is claimed until independently recorded.
