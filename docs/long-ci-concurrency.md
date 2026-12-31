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
