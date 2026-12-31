# AC-13 through AC-16 closure checklist (2026-12-31)

This is an evidence plan, not a new acceptance definition. Keep the four rows
[Open in the acceptance register](acceptance.md) until the original criteria
have been demonstrated using applicable exact integrated sources. A blocked
or unsupported feature does not become accepted because a proof, test, or
benchmark exists elsewhere. Human-dependent real publication, signing and
provisioning remain excluded from the automated engineering delivery, not
simulated as successes.

## AC-13: sustained input quality

Existing reproducible CI commands are `python3 -B scripts/mutate_budget.py`,
`mutate_dispatch.py`, `mutate_output.py`, and three cargo-fuzz campaigns. The
retained urgent main Reference #108 actual sanitizer fuzz executed 199,313
manifest, 769,334 registry and 245,800 lock cases, 91 seconds per family.
Earlier hosted targeted mutation counts and regression suites remain linked
from `progress.md`; these are not a global mutation coverage percentage.
The latest corrected integrated official tests, current source-linked
regressions and hosted fast gate remain separate exact evidence classes.

Closure order:

1. Record exact source SHA, tool versions, per-campaign compile result,
   mutated/killed/survived/unbuildable/timeout counters and independent
   unmodified baseline. Survivors remain visible; classify equivalent ones
   with reasoning and add regressions for materially surviving behavior.
2. Extend sustained sanitizer campaigns on the three existing input families
   to a separately agreed local time budget with fixed seeds, corpus digest,
   actual number of executions, elapsed time, crash/artifact status and
   coverage deltas (if measurable). Preserve the current short CI gates;
   do not increase hosted billable time or runner settings without approval.
3. Prioritize targeted properties for new production boundaries: complete
   artifact receipt and canonical owner sets, raw byte span correspondence,
   selection/age/range boundary, independently reconstructed exact changed
   path roster, and mutation-regression pairs for known Node owner stage vs
   generic recovery and new typed lifecycle scopes. Generic input fuzzing
   does not itself exercise all these stateful paths. Use bounded fixtures,
   never live package scripts, private repositories or uncontrolled network.
4. Reconcile the final exact integrated campaign, important survivors,
   precise scope and remaining unexercised paths; no acceptance by test count.

## AC-14: SEC-01 to SEC-10 traceability

The production/proof/runtime distinction is already recorded in
`verification/boundaries.md`. The current local model registry has 33
independent Z3 models (443 UNSAT and 258 satisfiable controls on both fixed
versions); mathematical Verus 24/0 and direct production-linked Kani, Loom
and Miri are different claims. Do not replace latest integrated actual
execution with these earlier independent records.

| SEC | Existing boundary | Evidence still needed for the original requirement |
| --- | --- | --- |
| 01 | Scoped resolver/channel/worker guard; private synthetic response/log checks | Exact integrated test of credential non-disclosure under accepted and denied input, interruption and logs. A real secret store or target identity must remain an external dependency, not a mocked claim. |
| 02 | Local Git/SCM projection and conditional recovery, abstract CAS/approval invariants | Disposable authorized publication/reconciliation including lost response and competing state; worker read-only evidence and external server policy separate. |
| 03 | Grant route/workspace/manager/package matching, deny aliases; scoped mathematical model | Exact composed trusted grant issuance and channel binding, end-to-end wrong-scope denial and post-revocation behavior. |
| 04 | Exact registry path, GET-only route, loopback TLS/redirect controls | Actual approved destination enforcement in supported runtime; TLS, DNS and real endpoint ownership are external trust boundaries. |
| 05 | Partitioned jobs, rootless hosted private workers, bounded scheduler/bytes | Exact integrated concurrent writable-root and physical cgroup observations with same source; not inferred from algorithmic memory permits. |
| 06 | Offline no-network worker and scoped broker/channel tests | Runtime network-denial observations, and proxy-only connected execution if supported. Never assert connected egress from offline launch flags. |
| 07 | Trusted policy intersection and independent quota/merge Kani, abstract logic | Compose source identity/trust, exact policy, approval and effect authorization; preview is not permission. |
| 08 | Deadline/revocation checks, bounded refund and retry, delayed local TLS | Actual supported-runtime cancellation/crash cleanup and no use after revocation; remote invalidation external. |
| 09 | Independent partitions, receipt/owner/graph controls and scoped math | Integrated multi-member mixed manager lifecycle, every grant and receipt separately bound, no inferred union from group identity. |
| 10 | Current private probes attach no shared package cache | Demonstrate disabled private reuse and cleanup on policy change; if a cache is implemented, test scope/expiry and physical isolation independently. |

Closure: run registered exact full proof suite with audited tool/versions and
bounds; list failed/timed-out/unproved scopes without silently registering
them; map each SEC to actual supported runtime evidence. Direct production
proof targets should be chosen from open security properties, not modeled
preview functions merely to grow counts. No universal theorem of parser,
network, OS, SCM, crypto, concurrency or real secret noninterference follows.

## AC-15: comparable performance

The grouping worker peak 65,536 KiB and <=25% reference peak gates remain
mandatory. Existing same-output cold 512-declaration native batching, direct
original comparison and large-four regression evidence remain exact to their
previous releases. The direct comparison is one selected synthetic operation,
not a whole-system multiplier; raw normalized results/source process scope,
startup and sample gaps are recorded separately.

1. On the final integrated optimized executable and fixed original reference,
   repeat digest-pinned `scripts/public_npm_operator_cost.py` 512 cold plus
   representative public case(s), 4 unsampled + 2 sampled balanced AB/BA
   rounds, exact output normalized equality and retained checkpoint JSON.
   Measure same-source pre/post where causal attribution is needed; do not
   multiply different comparisons. Retain throughput, p50/p95, CPU, wait4
   RSS, sampled child RSS/PSS/GiB-seconds, I/O, sample gaps, host/tool config.
2. Re-run grouping peak gates and scope-correct same-operation warm/mixed
   contention cases. Include cgroup peak/area on actual supported worker
   environment; if unavailable locally, do not infer it from child RSS.
3. Use optional `scripts/git_scale.py --workspaces` with distinct unowned,
   pending and paired scopes; verify exact state/bytes independently, do not
   compare an intentional hold with a prior successful state transition.
4. Investigate reproducible adverse per-case CPU/latency/memory; distinguish
   sampling noise from a changed contract. Prior mixed-colocated CPU +4.48%
   caveat and historical large-four run-order effect remain until exact
   follow-up, not automatically resolved by previous aggregate improvements.

Every measured sample, rejected mismatch, resource limit and causal caveat
stays in `docs/benchmark-evidence/`; production traffic is not required for a
synthetic benchmark, but a synthetic benchmark is not production evidence.

## AC-16: automated disposable recovery and shadow

Existing actual native package previews on both architectures, 20 complete
cross-revision recovery cycles, later 5-cycle proof, exact branch CAS and
read-only public shadow evidence are in `recovery.md`. Current urgent retained
Reference #108 actually failed old branch assumptions; exact local SHA-1 and
SHA-256 repaired comparator passed all nine snapshots per format with 32
known-owner pending stage/restore denials, but the later repaired hosted
Reference must still reach a terminal actual result.

1. Take exact integrated binary, packaging and signed-claim *fixture* identity;
   verify archive, extracted binary, SBOM and input corpus hashes. Run
   `scripts/rehearse_preview_recovery.py` and existing cross-revision rehearsal
   against disposable directories only, preserving interrupted exit, wrong-pin
   and unchanged source/state controls; repeat same-SHA actual local CLI
   checks and latest native Linux architecture jobs.
2. On frozen reviewed shadow pairs, run `public_shadow_export.py` and
   `public_shadow_soak.py` with an explicit planned duration, multiple
   repeated passes, exact normalized plan fingerprints, redacted diagnostics,
   retained process/memory/FD measures; check no source/ref changes, unexpected
   decisions or leaked tokens. Longer shadow is a separate observation from
   prior synthetic 20-cycle package recovery.
3. Compose the disposable worker and publication/reconciliation paths using
   existing `rehearse_private.py`, `rehearse_publication.py`,
   `rehearse_worker_switch.py` and focused tested components. Explicitly
   observe for the same scope: lost response, interrupted atomic write,
   revoked grant, actual resource exhaustion, stale/concurrent approval and
   rollback. Reconcile actual final branch/ref/file/artifact/worker state,
   no duplicate effects, deterministic denial and retained audit evidence.
4. If integrated disposable connected worker or authorization is still absent,
   mark uncovered case open; no real credentials, signed publication or
   target service should be invoked to satisfy a synthetic engineering gate.
