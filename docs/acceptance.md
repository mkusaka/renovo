# Engineering acceptance register

**Decision: no-go.** A green workflow is evidence for its revision and declared test
scope, not an overall completion signal. Record observations at their tested commit
in [the implementation ledger](progress.md). The pinned Renovate revision remains
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114` until a reviewed conformance run
explicitly accepts a new one.

## Scope

The goal is a usable replacement for Renovate, implemented independently in safe
Rust. Worker isolation and bounded resources remain release requirements, even
when the grouping or manifest result matches the reference.

The engineering completion checklist excludes third-party or human-only
publication and deployment actions (for example publication to a third-party
Homebrew tap, external account provisioning, production write activation and
approval of a signing identity). Distribution code, automated build and package
checks, provenance-verification code and documented safe promotion/rollback
procedures remain in scope. A passing local rehearsal is not actual production
authorization. Do not publish release assets or deploy to external systems on the
basis of this register. Automate the relevant checks using public or synthetic data
and disposable infrastructure without production credentials.

## Required gates

Mark a row verified only when its evidence identifies the source revision, test
input or reference digest, environment and result. Record the tests skipped and
why; do not count them as passes. Light output or documentation differences may be
recorded explicitly, but cannot hide a missing major feature, loss of
authorization boundaries or a wrong update. Keep the register open until the
final integrated revision satisfies every engineering gate.

| ID | Phase | Acceptance requirement | State |
| --- | --- | --- | --- |
| AC-00 | P0 | Locked independent Rust workspace, no first-party unsafe, formatting, all-target Clippy with warnings denied, nextest, dependency review and maintained coverage floors. | Open |
| AC-01 | P1 | Reproduce the pinned Renovate and real public policy corpus. Run every required oracle, including default-policy behavior and explicit migration separately; document intentional differences. | Open |
| AC-02 | P2 | Reproducible, versioned provider contracts and plan serialization; exercise independent client implementations and invalid version/identity cases. | Open |
| AC-03 | P3 | Enforce SEC-01/02/03/04/06/07/08/09/10 at trusted boundaries; independent per-job grants, scoped proxy/authentication, cancellation and expiry, no private cache cross-scope reuse. Use test registries and no production credentials. | Open |
| AC-04 | P4 | Actual isolated execution, separate workspaces, enforced resource and egress limits, safe cleanup under concurrency and cancellation; never silently bypass isolation. | Open |
| AC-05 | P5 | Real configuration semantics: precedence, inheritance, presets, templates, custom managers, ranges, migration and explicit unsupported behavior. Compare both original pinned public JSON5 files without substituting another policy. | Open |
| AC-06 | P6 | Independent provider registration and compatibility harness with documented protocol and contributor path; no Renovate runtime dependency. | Open |
| AC-07 | P7 | Reproduce version choices, scheduling/timezone, minimum age, grouping and workspace ownership without losing or duplicating declarations or unioning authority. | Open |
| AC-08 | P8 | End-to-end extraction, controlled resolver, independently verified artifact changes and publication/reconciliation in an authorized disposable test target. Replay failures and lost responses without unintended duplicate operations. | Open |
| AC-09 | P9 | Priority ecosystems: Actions, Docker, npm, Bun, Terraform, NuGet, custom regex, pnpm, Yarn, Cargo, Bundler, Python, Go, JSONata, custom datasource and GitHub. Real manifest updates and native/isolated lock regeneration for applicable managers with unrelated files unchanged and idempotent replan. | Open |
| AC-10 | P10 | Cover 124 managers, 86 datasources, 58 versioning modules and 11 platform modules at the current pin by capability, not merely names or fixture counts. Maintain the [capability-to-test ledger](provider-capabilities.md) with explicit supported, held and unimplemented slices. | Open |
| AC-11 | P11 | Branch/PR lifecycle, limits, maintenance, dashboard, approvals, rebase, recreation, cleanup, automerge metadata, review/labels/body, and policy-controlled post-update behavior. End-to-end conformance for major use cases with no duplicate PRs or unauthorized writes. | Open |
| AC-12 | P12 | Repeatable inventory diff and automated affected-provider/contract detection with validated upstream inputs; migration/replay tests and update/revert guidance. | Open |
| AC-13 | P13 | Sustained fuzzing, property and mutation coverage on key input paths; explain surviving important mutations and retain regressions. | Open |
| AC-14 | P14 | Map SEC-01 through SEC-10 to production code, proofs and runtime evidence. Separate Verus logic, bounded Kani checks, concurrent histories/Loom, Miri and OS-dependent integration; document assumptions and proof bounds. | Open |
| AC-15 | P15 | Same-input baseline/candidate/reference performance measurements with output equality. Retain grouping worker 65,536 KiB and 25% of upstream peak gates. Include RSS/PSS, child/cgroup memory, GiB-seconds and throughput, CPU, latency, I/O and cold/warm/mixed/contention cases; investigate reproducible regressions. | Open |
| AC-16 | P16 | Representative automated read-only shadow and disposable recovery exercises: apply loss of response, interrupted atomic update, revocation, resource exhaustion and rollback, then reconcile actual state; no secret leakage or unexplained plan differences. | Open |
| AC-17 | P17 | Automated supported target builds, reproducibility/package/verification and safe install/upgrade/rollback rehearsals, documented platform isolation constraints and supported distribution methods, independent reference refresh and contributor onboarding. External human-only publication or authorization is excluded, not treated as passed. | Open |

## Scheduling and integration

Keep four independent execution lanes active while runnable work remains.
A lane that finishes or waits for a workflow takes the next unblocked slice.
Do not conflate four active lanes with four simultaneous heavy builds: serialize
memory-intensive Cargo builds and proofs on a constrained host. Keep independent
trees and one integration owner; share only dependency and tool caches.

| Lane | Active slice | Next independent slice |
| --- | --- | --- |
| Integration and evidence | Recover the pending verification branch without dropping its tested history. Validate the resulting tree and read back the new main ref. | Reference runners, coverage, proof and dependency checks; capability/evidence register. |
| Configuration/oracle | Original public JSON5 policy and explicit default/age/selector cases. | Template, grouping, lifecycle and migration comparisons for real policy input. |
| Recovery/safety | Restore restart-probe validation and verify every previously skipped CI stage. | Artifact-pair recovery, runtime isolation and formal/operational evidence. |
| Execution/providers | NuGet pinned and candidate lock-path comparisons and shared resolver ownership. | Additional independent lockfile regeneration, native provider conformance, performance. |

States are ready, running, waiting for concrete evidence, verified at a revision,
integrated at a revision, or done for the explicit slice. A workflow's queue,
individual worker termination or a locally passing unit test does not end the
overall task. Integrate fast-forwards without rewriting main. When a hosted
workflow is queued, a local run of the same validated tree and appropriate scope
may support integration; retain the outstanding hosted check. An actual failing
test, unexplained difference or missing security/platform verification is not a
queue and must not be waived.

## Resumption checkpoint (2026-12-31 UTC)

- Previous main `2b7354e1784a5412720de736f56e67090b3e978918551958c100cd877fc805ca`
  has successful CI, Reference and native candidate push runs. Preview signing
  is not demonstrated by those runs.
- Advanced main to `7b59b0da61a7fdf8e1c4cb04c39971330a825853292ccc76c926d5467bc4e6ec`
  on the basis of its successful [branch CI](https://github.com/mkusaka/renovo/actions/runs/52923182948)
  and a checked fast-forward. This does not verify the final candidate.
- Preserve the remaining ten commits through
  `57176f60dde5b5d268f55c7dd53d98dafc50971984cbfb061e5665feff07db91`.
  Its [branch CI](https://github.com/mkusaka/renovo/actions/runs/52930224182)
  failed in two restart fixture tests; subsequent stages were skipped. The
  fixture-only change preserves the installed executable and applet identity;
  see [the restart fixture evidence](recovery.md#exercise-native-restart-probe-fixtures).
- Rerun the complete CI flow and the three-argument pinned reference suite with
  the integrated tree, plus the public migration, timestamp and shared-lock
  comparisons. A prior successful reference stage is not a final proof.
- Local development uses Ohm if installed; official stable Rust is an independent
  gate. Use mold on Linux, pinned release binaries and locked dependencies.
  Review workflow pin updates with pinact if workflows change.


### Local continuation evidence

The GitHub verification branch
[d5719cb](https://github.com/mkusaka/renovo/commit/d5719cbfbfcd4180e74f81e683dfcb08a71cfef79e6393c67f68b46facf5b27e)
has the same tree as the reviewed local fixture repair and acceptance register.
At this revision:

- Official Rust 1.101.0 with mold 3.1.0 passed fmt, all-target Clippy with
  warnings denied and the concrete retry/queue replay. Dependency review
  recorded 95 normal and 98 fuzz registry components.
- Full Nextest passed 1,526 tests, with 34 ignored/environment-specific
  tests excluded from that invocation. Separate loopback TLS and paired
  revocation checks passed seven and one tests respectively. The doc test
  target contained zero cases. All 736 Python tests passed. The first test
  build exhausted the workspace's disk; clearing 13.6 GiB of generated dev
  artifacts and disabling local debug information/incremental build output
  allowed every ordinary test to run, without changing the source, test set
  or compiler. The independent reference replay and hosted CI have separate
  outcomes. This host cannot perform the complete rootless namespace and
  cgroup probes; keep the hosted environment checks open.
- Supplemental pinned comparisons passed 20 timestamp plans and 60
  declaration decisions, the 43-snapshot/63-file migration inventory,
  the two disabled-automerge Pi plan controls, 12 projected digest reviews
  and 16 standalone pnpm age guards. The two original public policies
  still hold for full planning. The standalone *omitted* npm range strategy
  comparison correctly identifies 11 manifest differences of 13 cases and
  two upstream lock-only decisions; this is an unresolved compatibility
  boundary, not a skipped or passing reference gate.

Independently verified, later implementation slices are being integrated.
The actual public best-practices candidate inspector compared 360 candidate
policy observations and 60 group/slug decisions against the fixed reference
with no difference in those observations. It grants no publication or
configuration execution authority. The pnpm shared leaf proposal now handles
two independently regenerated multi-version cases while keeping the
existing artifact and write holds. The NuGet path comparison, cache admission
probe, capability register, recovery refinements and sampled memory-cost
checks add separate evidence. See their respective guides for bounds and
controls.

These observations do not complete AC-05, AC-07, AC-09, AC-10 or AC-11.
Continue inspecting full-policy planning, resolver and lifecycle paths.
The next integrated tree must be validated again, including newly added
read-only exact versioning, complete offline Quay page catalogs and the
full reference driver. Local implementation and isolated candidate success
are not the same as an integrated main gate.

### Hosted retry checkpoint

The [d5719cb retry](https://github.com/mkusaka/renovo/actions/runs/52963072453)
passed formatting, replay, dependency inventory, Clippy, Nextest, doc tests,
debug build and the path-remapped preview build on the hosted Ubuntu 26.04
runner. Two restart fixture tests still failed in the Python step; all
following job steps were skipped. Replacing the command-derived fixtures
with independent compiled native probes leaves the production assertions
unchanged. The full Linux-focused fixture suite passed 15 tests in both
GNU and verified upstream uutils local environments. This is an isolated
fixture repair; the retry must confirm the full hosted gate.

Separately, the three-argument fixed-reference suite completed on the
unchanged d5719cb Rust source (release binary SHA-256
`3aee7324755dc0650eb8104d73a93108ce7f4f68dff76327e2974366f6f8e226`)
with exit 0 and all 27 public replay stages passing. The release was for
comparison only, not a signed or path-remapped distribution artifact. The
omitted npm range strategy comparison remains a known unresolved gate.

### Continued integration evidence

The first integration build from the continuation tree passed 49 of 49
official stable Nextest cases (best-practices, exact versioning, pnpm and
Quay pages), with no skips. Its development binary SHA-256 was
`bdde9abe0f06f2b449645ac62ee79d62fc6c47251353f86ac3100bbc2e7ea463`.
Independent reference comparisons passed eight native exact-version
snapshots and nine upstream lookups, plus the existing Docker oracle's
9,706 tag order checks, two upstream Quay pages, 622 of 631 expected
calendar/ordering outcomes (nine explicitly classified differences), and
360 candidate policy plus 60 group observations on the two original public
configurations. The independently regenerated pnpm 11.29.1 shared-lock
slice passed two distinct-version cases, two frozen restores and unchanged
non-target importer checks, alongside the existing membership, peer, mixed
and virtual workspace controls. These are incremental scoped gates, not
whole-config parity or unbounded resolver support.

A later NuGet candidate has independent official SDK 10.0.405 verification
of two exact native leaf replacements (default and explicit custom path),
including independent locked restores and negative controls. The next
integrated reference job must rerun it on the fixed SDK, with no published
packages or external registry input.

### Full local integrated Rust verification

The expanded continuation tree retained the same Rust source, test and
lock objects throughout the full official Rust 1.101.0 verification:

- `src`: `0b153ea9bfe7fb24b03a71558cecdcab4f049314e46e25389d7bbf4b861e5338`
- `tests`: `75978f6a06cbc5b77024e1ae01c915a9bf1991966cf4cb5f5fb4df63fcb91ec5`
- `Cargo.lock`: `2fc91ddeb690cbdcfc79cb0c2e45b711d1265f7c5dd56077e23163667efed37b`

Formatting and all-target/all-feature Clippy with warnings denied passed.
Nextest passed all 1,554 ordinary cases across 159 binaries, with 34
ignored/environment-specific cases not counted as passed. The doc test
target had zero cases. The subsequent development binary SHA-256 was
`776db9c189e96c6c027c448f562cafe10456f8ded5428f5df50f093c91f8d7f2`.
The subsequent complete Python unittest suite passed all 779 cases without
skips. That exact binary passed both independent SDK 10.0.405 native leaf byte
comparisons and both frozen restores (four reference locks, four stale or
false-leaf controls), and the pinned group-merge oracle matched seven
groups and 14 members, with two deliberate heterogeneous-mode holds and
one trusted-policy hold. Neither command allows an external PR merge.

The new full-width single admission harness and four-member production
merge-condition Kani run passed zero failed checks of 788 and 299
respectively (bounded unwinds 2 and 5). Thirteen Z3 models passed 96
unsatisfiable obligations and 76 satisfiable controls. These bounds and
proof-to-source hashes are in [verification](../verification/README.md);
unrestricted concurrent and external OS behavior remain separate gates.

The corrected native-fixture verification branch
[c691bf9](https://github.com/mkusaka/renovo/commit/c691bf9ab0cef46984486331db78db9dc4c569fc3e509eb68d16d2176c0680a5)
passed all 737 Python tests locally at its exact fetched tree. Hosted
[CI #208](https://github.com/mkusaka/renovo/actions/runs/52966971514)
started after a queue delay; as of 12:53 UTC it was still running. The
previous hosted failure is not waived. An unresolved hosted environment
check stays open even when a same-source local subset passes.

The next unintegrated lanes are real-manifest lifecycle merge profiles and
quota policies, explicit local shared pnpm branches, central NuGet lock
paths and graph controls, further scoped versioning, broader formal
verification and a path-remapped package rehearsal. None closes all of
AC-00 through AC-17.
