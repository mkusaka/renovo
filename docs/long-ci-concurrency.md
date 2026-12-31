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

### Actual pending coalescing and native retention at second follow-up

At 17:44:03 UTC cf043 Reference #93 was still observed pending and
cf043 native #88 running; the separately verified replacement candidate
CI #249 was terminal green. Main
`77bfc97aaf6eaece863a7f08e0ff23d6e013e40aead7436c9fce07b947a7955a`
was read back at **17:44:19 UTC**. At 17:44:28–38 the connector
reported old ab47 Reference #92 still running its actual fuzz job,
intermediate cf043 Reference #93 completed/cancelled and its job list
still empty, and new [Reference #94](https://github.com/mkusaka/renovo/actions/runs/53010780930)
explicitly pending with zero listed jobs. Thus intermediate pending
coalescing is **actually observed**, not merely predicted from docs;
no intermediate job was observed assigned or executing. This does not
measure a billing invoice or prove a numeric charge of zero.

The same boundary now supplied actual native running-vs-pending
observations: old cf043 native #88 retained both architecture jobs
164138935317 and 164138935589 running Nextest after the new readback,
and new [native #89](https://github.com/mkusaka/renovo/actions/runs/53010781035)
was pending with an empty job list. The two long workflows therefore
each retained an actual running job across an observed new-main event;
Reference separately coalesced an actual intermediate pending run.
The required checks, runner configuration and permissions remain
unchanged. Current latest pending will need its own terminal evidence;
older terminal success does not transfer to latest main.

### Retained original Reference completes successfully

At 17:45:48 UTC the original ab47 Reference #92 was actually terminal
**success**, after the 17:42:31 and 17:44:19 follow-up main updates.
Its retained fuzz job first logged 17:35:03.033 UTC and last logged
17:45:10.588 UTC: 607.555 active log-seconds, 317.033 seconds wait
proxy from original main readback. It completed 249,549, 799,423 and
310,677 bounded campaign iterations, each 91 seconds, after the
other required Reference jobs (compare/verify/coverage) independently
succeeded. At the same observation, intermediate cf043 Reference #93
remained cancelled and latest 77bfc Reference #94 changed from pending
to queued. No new-Reference first-log or exact queue-wait result is
claimed before its jobs actually start.

For completeness, the *supplementary* full old Reference after sample
includes other required jobs beyond the limited three-job before/after
table: verify 203.249 active log-s, coverage 220.661 active log-s,
fuzz 607.555 active log-s, plus compare 639.960 = approximately
1,671.425 active job-s. This full success was retained after two new
main pushes and is direct evidence that the policy serves its intended
purpose. It is not a monetary cost estimate, and is not directly
compared with the earlier truncated *three-job* cost sample. The older
actual passing result remains bound to ab47; the latest 77bfc needs
its own validation. Native old cf043 #88 and latest pending #89 still
needed terminal observation at this point.

### Retained native architecture pair completes successfully

At 17:50:25 UTC old cf043 native #88 was actual terminal **success**
for both architecture builds, despite the later 77bfc main push.
Latest native #89 had changed from pending/jobs-empty to x86-64
actually executing checkout, ARM queued. This establishes both long
workflow groups retained running work to terminal success, rather than
merely retaining a job briefly and then cancelling it.

| Main SHA / workflow | Job ID | State | First log | Last log | Wait proxy (s) | Active log span (s) |
|---|---|---|---|---|---:|---:|
| cf04390 / native #88 | 164138935317 | x64 success | 17:42:47.578 | 17:50:16.149 | 16.578 | 448.571 |
| cf04390 / native #88 | 164138935589 | ARM success | 17:42:53.731 | 17:49:45.370 | 22.731 | 411.639 |

Both ran 1,763/1,763 Rust tests +34 documented skips and exact native
packaged recovery (interrupted exit72, digest refusal, restored prior,
no retry rename, source unchanged). Aggregate pair active860.210 job-s,
not billing or a cost-savings estimate. Both arches' actual production
artifact digests and limited log lines are in the evidence JSON.
Protected review/attest/verify were conditionally skipped. Library
availability and external human operations are separate; no deployed
or signed release asserted. Latest 77bfc native and Reference still
require their own independent terminal success; old evidence is not
transferred.

### Repeated retention and previously pending replacement completes itself

The latest pending 77bfc Reference/native were independently assigned
and completed; they did not borrow the older ab47/cf043 successes.
Julia main `60e4e25095ce81f853405ebba58b7aef3840be1d2388e5a49e672d6969d92aa6`
read back at 17:54:04 UTC. After quiet work ended, the 17:57:42 check
showed replacement Reference/native still running and Julia
Reference #95/native #90 pending. The next proof/evidence-only main
`b3a63008810dc4547eeda249178d6284d54101343135e786744585154e505cc5`
read back 17:58:06 UTC. At 18:01:36 old replacement Reference still
in-progress, intermediate Julia Reference now cancelled, new b3a
Reference #96 pending; replacement native terminal success and Julia
native running. b3a only affected the Reference/fast-CI path filters
and did not trigger a native matrix. At 18:04:01 replacement Reference
#94 all four actual success, b3a all four assigned/running, Julia
native ARM success/x64 actual running. This is additional direct
retention and coalescing evidence, not a claim every intermediate SHA
receives every hosted gate.

Actual 77bfc previously pending job execution, same readback/first-last
proxy definition:

| Workflow | Job ID | State | First log | Last log | Wait proxy (s) | Active log span (s) |
|---|---|---|---|---|---:|---:|
| Reference #94 | 164140178899 | compare success | 17:48:12.582 | 18:01:42.939 | 233.582 | 810.357 |
| native #89 | 164142618862 | x64 success | 17:50:21.440 | 17:58:03.967 | 362.440 | 462.527 |
| native #89 | 164142619268 | ARM success | 17:50:40.100 | 17:55:56.390 | 381.100 | 316.290 |

Aggregate this limited same three-job after sample 1,589.174 active
job-seconds. The wait proxies are observably longer for the latest
pending SHA, which is the expected possible tradeoff of retaining
running evidence; exact scheduler queue delay/cost/invoice remain
unavailable. This source also has additional actual reviewed features
compared with prior ab47, so active-time differences cannot isolate
policy effect. The full previously pending Reference ultimately passed
all compare/verify/coverage/fuzz gates. Actual compare public stages
27/27, failures={}, optimized binary07978f8e… and exact helper8290b730…
(full hashes in raw evidence), repaired matcher and Maven controls
also executed. The two native jobs each passed1765/1765+34 skipped and
actual packaged exit72/refused wrong pin/restored/source unchanged/no
retry rename. The evidence is exact to 77bfc, not any newer SHA.

### Additional exact retained action Reference and PVP native success

The Action main `65cb8901009508420e6532cb794f5ee217162ef0f48ac9a208532e48140f2d54`
read back at 18:12:32 UTC; PVP `75930f90b216d586ed0038eae3f32b1f25dd15e056b6fa1991faf5f564f325a5`
at 18:17:50, reviewed-stage `fd24d06a621906640134eca0c6cfbb6e5526959e1ec51f745e218d3ce71a5fea`
at 18:24:22, and workspace/Pip recovery
`5811ee6acfe5928f85415a4faae87a53e0bb3ef2251654d6005ca35a11868b12`
at 18:29:08 UTC. At 18:31:11, the old Action Reference #98 compare
was still active (verify, coverage and fuzz successful), PVP native
#93 x64 still executing (ARM successful), while intermediate PVP
Reference #99 and reviewed-stage Reference #100/native #94 were
pending-cancelled without assigned jobs. New workspace/Pip Reference
#101/native #95 were pending. At 18:35:35 both older retained groups
actually reached terminal success while the new main long workflows
were queued. Actual status and jobs identify the exact older SHA;
the latest source still requires separate applicable results.

Selected first/last-log proxies (not scheduler or billed compute
time), using each original exact main readback:

| Workflow | Job ID | First log | Last log | Wait proxy (s) | Active log span (s) |
|---|---|---|---|---:|---:|
| Action Reference #98 | 164154877197 compare | 18:15:59.634 | 18:35:12.666 | 207.633 | 1153.032 |
| Action Reference #98 | 164154876702 verify | 18:15:58.880 | 18:19:30.478 | 206.880 | 211.598 |
| Action Reference #98 | 164154877548 coverage | 18:15:58.869 | 18:20:20.776 | 206.869 | 261.907 |
| Action Reference #98 | 164154877437 fuzz | 18:15:59.431 | 18:25:17.800 | 207.430 | 558.370 |
| PVP native #93 | 164157802493 x64 | 18:22:12.343 | 18:31:15.825 | 262.342 | 543.482 |
| PVP native #93 | 164157802847 ARM | 18:22:22.256 | 18:29:20.644 | 272.256 | 418.388 |

The full retained Action Reference comprises roughly 2184.907 active
job-seconds and PVP both architecture jobs 961.870. The limited
three-job (compare + two architecture jobs, from different source
SHAs) sample 2114.902s is not a causal cost comparison and is not
used to claim savings. Additional features and current-run queue
conditions differ from earlier samples; no invoice or runner capacity
measurement is available. Raw actual public/formal/coverage/fuzz/native
evidence with exact source SHA is [retained here](recovery-evidence/repaired-chain-hosted-gates.json).

### Workspace/Pip native retained after metadata; latest Gradle pending

Workspace/Pip `5811ee6acfe5928f85415a4faae87a53e0bb3ef2251654d6005ca35a11868b12`
main readback18:29:08 UTC; metadata
`155e939321bbbeb29212857e8796b2b74b95cad95493485b73218bf3cc3451dc`
main readback18:39:54. At 18:37:49 older workspace/Pip native
#95 was executing both arches and its Reference #101 had been
assigned (compare/coverage/verify executing, fuzz queued). At
18:40:28 both older native jobs were actually active during the
intermediate metadata main update. By 18:44:38 older workspace/Pip
both architecture jobs were terminal success, Reference compare/fuzz
still active, and intermediate metadata native #96 already active.
Gradle `80bf7cc8c27362084b257f64ee5a856ab7faa9ef742ed0ba04dff11d9073090a`
new main readback was independently confirmed by 18:46:16 UTC;
the exact earlier successful tool completion time was not recorded,
so this is an observation bound, not an exact wait origin.
At 18:48:57 metadata Reference #102 was cancelled (no assigned jobs
at the earlier pending observations), metadata native #96 still
running, and latest Gradle Reference #103/native #97 were pending.
This records running work retention separately from intermediate
pending replacement, not a passed latest gate.

Actual old workspace/Pip retained native #95 first/last log proxies,
relative to the exact original 18:29:08 readback:

| Job ID | First log | Last log | Wait proxy (s) | Active log span (s) |
|---|---|---|---:|---:|
| 164162189731 x64 | 18:33:55.305 | 18:42:03.856 | 287.305 | 488.552 |
| 164162190168 ARM | 18:36:17.196 | 18:43:10.247 | 429.196 | 413.051 |

The two actual successful architecture jobs total ~901.603 active
log job-seconds, and both independently passed 1783 Rust +34 skips,
867 Python and native packaged recovery. This is additional
same-definition job timing evidence, not a scheduler-assigned exact
delay or actual billed minutes, nor a comparison holding source,
runner, or workload constant. Raw source-bound artifact/test/recovery
lines are preserved in the [selected hosted evidence](recovery-evidence/repaired-chain-hosted-gates.json).

### Retained workspace Reference and metadata architecture gate

At 18:51:36.610 UTC grouped proof/evidence
`19baa52fceeac439e48c8c6cd3104a7cb173a088c4b0e31d59dff1c432e97332`
read back on main via four-commit normal FF. At 18:55:52 old
workspace/Pip Reference #101 all compare/verify/fuzz/coverage
actually terminal success, and intermediate metadata #96 both
architectures terminal success. Latest Gradle Reference #103 still
had no assigned jobs; new 19baa Reference #104 compare executing,
verify/fuzz/coverage queued. Gradle native #97 both architectures
assigned/executing; 19baa evidence-only path filter did not create
a new native matrix. This further demonstrates retained older
work and actual later separate execution. Neither earlier exact
result is transferred to latest source.

Timing proxies for completed old workspace Reference relative to
18:29:08 readback and Metadata native relative to 18:39:54:

| Source / job ID | First log | Last log | Wait proxy (s) | Active log span (s) |
|---|---|---|---:|---:|
| 5811 / compare164164065446 | 18:37:24.442 | 18:55:18.286 | 496.442 | 1073.844 |
| 5811 / verify164164064899 | 18:35:34.074 | 18:39:21.078 | 386.074 | 227.003 |
| 5811 / coverage164164065188 | 18:36:19.550 | 18:41:23.151 | 431.550 | 303.601 |
| 5811 / fuzz164164065477 | 18:38:14.697 | 18:46:55.140 | 546.697 | 520.443 |
| 155e / x64164167792071 | 18:43:47.788 | 18:52:01.131 | 233.788 | 493.343 |
| 155e / ARM164167792424 | 18:44:29.690 | 18:51:24.621 | 275.690 | 414.931 |

Old full Reference active log span totals ~2124.891 job-s, native
pair ~908.274 job-s. Different exact production source inputs,
queue conditions and potentially runners are not controlled;
these are active-log/first-log proxies and not billed runtime,
cost savings, or elapsed group wall. The actual terminal gate
details and source-specific raw logs are
[separately retained](recovery-evidence/repaired-chain-hosted-gates.json).

### Retained proof-group Reference and two more native gates

After the 19baa exact main readback18:51:36.610 UTC, full
Reference #104 completed successfully despite the next release
catalog main update18:56:56.644 UTC. Its compare log actually
ended19:06:50.067, verify19:00:46.754, coverage19:00:33.037
and fuzz19:08:46.524. The aggregate active-log proxy is
1924.800 job-seconds (compare672.287, verify253.066,
coverage276.980, fuzz722.466; rounding). Both older Gradle native97
and release-catalog native98 independently reached full actual
architecture success. Their selected first/last log timestamps,
digests and actual gate outcomes appear in the linked JSON.
Conan and grouped evidence main FFs occurred19:13:37.372 and
19:13:41.910 UTC. Long queues and scheduler state remain
separate from measured active-log spans; no billing inferred.

### Further retained catalog Reference and Conan architecture gate

After a7a release-catalog main readback18:56:56.644 UTC, its
Reference #105 was active while Conan and grouped 436a main
normal FFs occurred19:13:37.372 and 19:13:41.910 UTC. Conan
Reference #106 was cancelled while pending; grouped Reference
#107 was observed pending then separately started and all four
actual jobs assigned. Older a7a Reference all four completed
successfully, compare last log19:21:30.263 UTC. Conan native #99
was retained and both architectures succeeded.

Selected actual job first/last log UTC:

| Job | First log UTC | Last log UTC | Active log span (s) |
|---|---|---|---:|
| 105 reference-compare 164179663251 | 19:08:52.743 | 19:21:30.262 | 757.519 |
| 105 reference-verify 164179663352 | 19:08:53.375 | 19:13:19.953 | 266.578 |
| 105 reference-coverage 164179662792 | 19:08:52.400 | 19:13:23.181 | 270.781 |
| 105 reference-fuzz 164179663400 | 19:08:52.621 | 19:17:34.833 | 522.213 |
| 99 native-x64 164181923261 | 19:13:52.839 | 19:21:07.593 | 434.753 |
| 99 native-arm 164181923864 | 19:14:35.312 | 19:22:04.942 | 449.630 |

Actual completed work on older exact inputs is retained. Timing is
first/last-log proxy only, not billed or controlled cross-version cost.
[Raw outcome/digests](recovery-evidence/repaired-chain-hosted-gates.json).

### Grouped evidence Reference retained through urgent repair FF

Grouped436a exact main readback19:13:41.910 UTC, urgent
9b41a416 normal main update19:33:31.451 UTC. The older grouped
Reference #107 successfully completed all four actual jobs despite
that update; final public comparison19:33:58.649 UTC. The new
urgent Reference #108 separately assigned all four actual jobs
after the old group finished. Actual results remain source-bound.

| Job | First log UTC | Last log UTC | Active log span (s) |
|---|---|---|---:|
| reference-compare 164185520061 | 19:21:35.954 | 19:33:59.184 | 743.230 |
| reference-verify 164185520456 | 19:21:36.304 | 19:24:55.267 | 198.963 |
| reference-coverage 164185520810 | 19:21:36.188 | 19:25:54.513 | 258.325 |
| reference-fuzz 164185519827 | 19:21:36.339 | 19:31:07.693 | 571.354 |

Active-log spans, not billed cost or a controlled speed comparison.

### Source-bound completed long gate latency summary

For the following complete observed job groups, source-specific first/last
log timestamps provide approximate critical-span and cumulative job-work
proxies. The reference rows include four required jobs; architecture rows
include the two actual build jobs, not conditionally skipped protected
jobs. Earliest start minus observed main readback is a wait proxy, not
the scheduler's precise enqueue time. Gradle's readback is known only by
the later observation bound, so its wait/end proxy is omitted.

| Exact gate | Jobs | Readback-to-first (s) | First-to-last (s) | Sum job spans (s) | Readback-to-last (s) |
|---|---:|---:|---:|---:|---:|
| Action Ref98 | 4 | 206.869 | 1153.797 | 2184.907 | 1360.666 |
| PVP native93 | 2 | 262.343 | 543.482 | 961.870 | 805.825 |
| Workspace Ref101 | 4 | 386.074 | 1184.212 | 2124.892 | 1570.286 |
| Workspace native95 | 2 | 287.305 | 554.943 | 901.603 | 842.247 |
| Metadata native96 | 2 | 233.788 | 493.343 | 908.275 | 727.131 |
| Gradle native97 | 2 | — | 453.378 | 893.039 | — |
| Proof-group Ref104 | 4 | 241.170 | 788.745 | 1924.800 | 1029.914 |
| Catalog Ref105 | 4 | 715.757 | 757.862 | 1817.090 | 1473.619 |
| Catalog native98 | 2 | 260.456 | 550.152 | 988.666 | 810.608 |
| Conan native99 | 2 | 15.468 | 492.102 | 884.383 | 507.570 |
| Evidence Ref107 | 4 | 474.045 | 743.230 | 1771.872 | 1217.275 |

These are separate exact completed workloads. Continued feature/proof
changes and differing source/runtime inputs, runner assignments and
queue conditions prevent treating these rows as a controlled timing
or monetary cost comparison. Pending replacement observations remain
separate and cancelled runs never counted as successes.


The repaired main f1915417 Ref111 reached actual terminal green; latest
compare cleanup 20:21:10.806 UTC, earliest reference job start 20:07:39.668,
first–last span 811.138s. Native103 earliest20:07:56.751, latest20:16:31.783
both native builds green. All jobs' timestamp proxies and selected actual
source-bound gates are retained. No invoices, wall-billing or controlled
throughput comparison inferred. The preceding true failures remain in
evidence with their own conclusions.
