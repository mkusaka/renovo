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
| AC-02 | P2 | Reproducible, versioned provider contracts and plan serialization; exercise independent client implementations and invalid version/identity cases. | Local verified; final main revalidation pending |
| AC-03 | P3 | Enforce SEC-01/02/03/04/06/07/08/09/10 at trusted boundaries; independent per-job grants, scoped proxy/authentication, cancellation and expiry, no private cache cross-scope reuse. Use test registries and no production credentials. | Open |
| AC-04 | P4 | Actual isolated execution, separate workspaces, enforced resource and egress limits, safe cleanup under concurrency and cancellation; never silently bypass isolation. | Open |
| AC-05 | P5 | Real configuration semantics: precedence, inheritance, presets, templates, custom managers, ranges, migration and explicit unsupported behavior. Compare both original pinned public JSON5 files without substituting another policy. | Open |
| AC-06 | P6 | Independent provider registration and compatibility harness with documented protocol and contributor path; no Renovate runtime dependency. | Local verified; final main revalidation pending |
| AC-07 | P7 | Reproduce version choices, scheduling/timezone, minimum age, grouping and workspace ownership without losing or duplicating declarations or unioning authority. | Open |
| AC-08 | P8 | End-to-end extraction, controlled resolver, independently verified artifact changes and publication/reconciliation in an authorized disposable test target. Replay failures and lost responses without unintended duplicate operations. | Open |
| AC-09 | P9 | Priority ecosystems: Actions, Docker, npm, Bun, Terraform, NuGet, custom regex, pnpm, Yarn, Cargo, Bundler, Python, Go, JSONata, custom datasource and GitHub. Real manifest updates and native/isolated lock regeneration for applicable managers with unrelated files unchanged and idempotent replan. | Open |
| AC-10 | P10 | Cover 124 managers, 86 datasources, 58 versioning modules and 11 platform modules at the current pin by capability, not merely names or fixture counts. Maintain the [capability-to-test ledger](provider-capabilities.md) with explicit supported, held and unimplemented slices. | Open |
| AC-11 | P11 | Branch/PR lifecycle, limits, maintenance, dashboard, approvals, rebase, recreation, cleanup, automerge metadata, review/labels/body, and policy-controlled post-update behavior. End-to-end conformance for major use cases with no duplicate PRs or unauthorized writes. | Open |
| AC-12 | P12 | Repeatable inventory diff and automated affected-provider/contract detection with validated upstream inputs; migration/replay tests and update/revert guidance. | Local verified; final main revalidation pending |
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

### Main resumption and verified package checkpoint

The corrected c691bf9 verification [CI #208](https://github.com/mkusaka/renovo/actions/runs/52966971514)
completed successfully, including the previously failed real Python stage,
mutation, resource, loopback TLS, paired, rootless networkless workers and
separate offline npm, Cargo and Bundler lock generation. Main advanced by
12 commits from 7b59b0d to c691bf9 by a normal fast-forward. The next
85-file continuation [b5a8606](https://github.com/mkusaka/renovo/commit/b5a8606639f71fc2a9128f0027e60c13f8df3eb93e3d8fd7571db0b1c3d90fd4)
was fetched at its exact verified tree, and [CI #209](https://github.com/mkusaka/renovo/actions/runs/52968776021)
completed successfully through the same isolation and lock worker gates.
Main advanced normally to b5a8606 and was read back at that SHA. The
main-only reference and native-preview workflows are independent; no
external package publication or signature authorization is implied.

The exact b5a8606 official optimized path-remapped native Linux x86-64
preview had these verified SHA-256 values:

- Executable: `ea0fd17cb5b71465dfcf6720718034375909803e9d8f7c128293d414f2d4aeca`
- Archive: `e110a19a6d89e7a056830267b3bf483f392cfaea9af74edb71b26cc385e6dd18`
- SBOM: `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`

Package verification, archive checksum and the extracted-versus-original
plan byte comparison succeeded. The local publication rehearsal replayed
29 cases. The self-host control checked two projects, 16 dependencies
and no updates; the two-direction debug/release peer matrix matched 125
edits and 88 registry pages in each direction. The real local preview
recovery also succeeded after interruption with an explicitly verified
archive pin, stale/wrong-pin rejection, restoration and repeated
verification without changing the source archive. These are bounded local
package tests, not signed artifacts, external release or production recovery.

The exact optimized grouping example was compared with pinned Renovate on
the same host: 21 matching ordinary requests measured 5,384 KiB vs
441,932 KiB peak child RSS (1.218%); five matching dense requests measured
6,044 KiB vs 711,804 KiB (0.849%). Both gates passed the 65,536 KiB and 25%
ceilings. This host was shared with ongoing work; do not infer an isolated
production throughput or latency ratio from these observations.

### Next continuation boundary

The next local continuation contains separately validated source-bound raw
public npm lifecycle profiles (eight comparisons covering four members),
root quota/dashboard/approval intersection (288 comparisons with 24
explicit conflict holds), local shared pnpm Git branch creation (including
independently regenerated lock bytes and SHA-1/SHA-256 trees), and four
SDK-verified default/custom/central/nearest NuGet lock paths. These are
read-only or disposable local inputs; the normal remote publication holds
remain. Additional independent Verus specifications verified 14 properties
with zero errors, separate from the production-code bounded Kani proofs.
The new focused official integrated Nextest target passed 50 of 50 cases,
including explicit same-major, the raw default comparison entry point,
new synthetic read-only fuzz seeds, nested NuGet and shared pnpm local
branch checks. The full next-tree Rust and reference gates are still being
validated. A separate ordinary `plan` comparison of omitted npm strategy
remains a known difference; the new bounded read-only projection must be
checked independently rather than silently changing legacy semantics.

Four active lanes remain assigned: integrated compatibility and evidence;
original public configuration and lifecycle; proof and recovery, including
real package checks; and verified resolver/lock graph plus resource
measurement. New queue work includes commit table, post-update option
projection, strict NuGet transitive graph proposals, isolated Yarn dedupe
controls, independent two-artifact recovery, additional proof and broader
provider implementation. All acceptance gates remain open.

### Second continuation validation

Official stable 1.101.0 formatting and all-target/all-feature Clippy with
warnings denied passed. Full Nextest ran **1,580 passing tests** across 162
binaries, with 34 ignored/environment-specific cases tracked separately;
doc tests contained zero cases. The tested production source, Rust tests
and lock objects remained the same during later documentation and proof
registration:

- `src`: `9780b8775568afa7b4dcdf4c8681b89a3a8ad91df31ea02d127fbc6bae147162`
- `tests`: `a11dd0e8da05bc8e1c4b31d08391313e1ac95ffd15c278ac23bf1f576c986336`
- `Cargo.lock`: `2fc91ddeb690cbdcfc79cb0c2e45b711d1265f7c5dd56077e23163667efed37b`

The development executable SHA-256
`63b984b31d3763ec2037c2fe14e1a77cca20fddeaadc904c229765bbece0051e`
passed these independent comparisons at the same Rust source:

- Seven pinned and seven native canonical same-major cases.
- Thirteen raw omitted-strategy npm manifest cases with zero differences
  in the explicit read-only projection. The two upstream lock-only
  updates remain observations, not verified lock changes.
- Forty-one raw default ordinary release-age decisions and the existing
  69 migration outcomes; two documented optional-timestamp policy
  differences remain distinct.
- Eight public repository merge-profile checks (four members), and 288
  root lifecycle checks (two public and four synthetic configurations),
  including 24 deliberate conflict holds; no unexplained differences.
- Four SDK 10.0.405 NuGet byte matches and four frozen restores, eight
  independent reference locks and eight stale/false-leaf holds.
- Fixed pnpm 11.29.1 complete existing comparison plus two distinct
  installed-version cases, two unchanged importers, two synthetic local
  branches and two remote-stage holds.

The final combined Python suite after the independently verified
package-source/recovery, proof and soak additions passed **795 tests**
with no skipped or failed cases. Concrete retry replay, dependency
review and capability table validation succeeded. Pinact 5.0.2 retained
the reviewed seven-day cooldown and verified the action pins/comments
for CI, Reference and native candidate workflows without changes.

C4's production quota/dashboard restriction Kani proof passed zero of
38 checks failed (bounded unwind 2). The [SEC evidence map](../verification/boundaries.md)
separates production code checks, abstract Z3 and Verus specifications,
bounded Kani proofs, concrete runtime observations and still-open
external isolation/credential conditions. Do not infer formal proof of
all repository operations from these separate models.

The one-hour public baseline soak used 240 passes, 3,840 case observations
and 11,520 native planner executions, with no errors, parent descriptor
drift or remaining direct children; the fixed executable and cohort input
were rechecked after completion. Its baseline revision and shared load
are explicitly different from the final target. The b5a8606 main
[CI #211](https://github.com/mkusaka/renovo/actions/runs/52970495506)
including SCM observation passed. The [native candidate build #73](https://github.com/mkusaka/renovo/actions/runs/52970495566)
passed both x86-64 and ARM64 package builds, ABI limits and checksum
inspection; signed/manual approval steps were skipped, not passed. The
hosted x86 binary differs from the local compiler build. Exact
cross-host reproducibility and the full scope of AC-17 remain open.

### Second continuation hosted and local verification

The immutable continuation source
`177805206f4c9b088996e841ef131ea7fb9c8d9ab115a99d8ab120df5fde4cac`
passed [branch CI #212](https://github.com/mkusaka/renovo/actions/runs/52972658110)
in full (1,580 Nextest passes, 34 skips; 795 Python tests; subsequent
rootless, networkless, resource and offline lockfile worker checks). Its
production SCM observation was correctly skipped on the validation branch.
The new native preview interruption and recovery test passed on hosted
x86-64. Earlier b5a8606 local `verify_reference.sh` independently completed
all stages, with the 27-stage public replay successful and no failed
comparison. That earlier comparison is not a substitute for an exact
final-tree Reference run.

The exact 1778052 source was separately built with official stable
1.101.0, locked dependencies, mold and path remapping. Local release
binary SHA-256 was
`ab12d8336c02486d3b7168bc71f252793e46b296c0a4442836e9022d1e8e767e`;
archive SHA-256
`deea6fb0b7360c9e4530d1741d52b21ddb334b3c3cf4c1047454e31c53c3d5ce`,
and SBOM SHA-256
`1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`.
Package verification and checksum succeeded, the packaged mixed plan
equalled the original, 29 replays and local self-host passed, and each of
two peer directions replayed 125 edits and 88 registry pages. The
interrupted local preview replacement exited at the expected boundary
(72), refused the wrong pin, restored and verified the approved archive,
was idempotent on retry, preserved the source and reproduced mixed plan
SHA-256 `f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`.
The first local invocation without Rust in PATH was rejected; the same
unmodified driver passed with the declared toolchain environment. The
hosted artifact has a distinct compiler build and digest. No external
release, signing or deployment was performed.

The [earlier Reference #77](https://github.com/mkusaka/renovo/actions/runs/52970495478)
was genuinely red in its verification and coverage jobs, not merely
queued. Its compare and fuzz jobs succeeded. We preserved the new
production source and fixed only the bounded proof driver logic
selection on old Z3 and the instrumented test-child profile destination.
The test assertion that the reviewed temporary working directory
remains empty is unchanged. The official Ubuntu Z3 4.8.12 package
reproduced the constant-array parser rejection; selecting `ALL` preserves
the exact assertions and checks, and both 4.8.12 and 5.5.0 completed the
independently registered proof suite, including the cohort and receipt
models (106 unsatisfiable obligations and 83 satisfiable controls on the
14-model review tree). A subsequent revision also registers the
independent graph model; the current integrated proof inventory is the
one checked into its own tree. On the corrected second continuation
sources, official Rust instrumented tests with the runner-owned
`LLVM_PROFILE_FILE` destination passed all seven NuGet and four shared
pnpm branch cases unmodified, including the formerly red case.
207 coverage profile files went to the separate runner destination.
The entire aggregate coverage and exact final hosted Reference workflow
remain required. Do not classify the old red as passed or waive future
failures.

### Third continuation engineering evidence

The production Rust source, tests and locked dependency objects tested
by the official 1.101.0 toolchain are:

- `src`: `8b0be32f32a7b33ef03166327ed60c27d4372c4b8e27ea4f832d9f3f1f0b7043`
- `tests`: `7329e6e1fa99863c9fa9c1d1818e733dc9cb1aead9b4f5685f3e21ae173baaae`
- `Cargo.lock`: `2fc91ddeb690cbdcfc79cb0c2e45b711d1265f7c5dd56077e23163667efed37b`

Formatting, all-target/all-feature Clippy with warnings denied, the
complete Nextest suite (**1,617 passing tests across 170 test binaries,
34 tracked skips**) and doc tests (zero cases) all passed. The full
Python suite passed **808 tests**, with zero failures or skips;
capability and dependency inventory validation reported 95 production
registry components and 98 fuzz registry components. Concrete retry,
full-width permit, merge intent, lifecycle quota and supervisor
reservation replays passed. Subsequent proof and documentation
commits preserved the above Rust objects. The full official development
executable SHA-256 is
`0a11d7d8ee5b276ce21172dcc8c2ca9c80f56c04cc788c63ce661b803e668b88`.

New implementation slices, not entire acceptance phases:

- Bounded explicit and raw-default Helm, Terraform provider and unlocked
  NuGet comparators. On an earlier combined official focused executable,
  21 fixed-upstream observations and 42 explicit/raw native observations
  matched. An existing lock or noncanonical catalog remains held.
- An explicit graph-preserving npm lock-only proposal. The fixed official
  npm 11.21.3 distribution independently created and updated the synthetic
  declarations through a disposable loopback registry; both advisory
  selections, the complete normalized proposed lock, unmodified third
  record, a frozen local installation, stale-receipt refusal and two empty
  advisory replans matched. The old manifest declarations are never
  reserialized and no package or worker is executed. The canonical
  locator normalization is explicit; this is not a live external registry
  or a general lock resolver.
- A conservative ordinary Go artifact-ownership hold plus reviewed direct
  leaf checksum proposals. Independent official Go 1.27.5 local fixtures
  preserve historical rows, verify new checksum pairs and compare four
  complete byte-equivalent results, four repeated verification results
  and stale/ordinary holds. An existing workspace or vendor setup remains
  guarded; the separately observed tidy behavior is not silently applied.
- Explicit bounded NuGet dependency graph and highest-existing Yarn
  selector previews. The focused integrated SDK comparison matched four
  NuGet graph byte/frozen outcomes and nine independent reference/frozen
  outcomes; invalid changes and ambiguous graphs remain held. The fixed
  Yarn parser/SemVer comparison matched five byte previews and held two
  unsupported graph cases with five idempotent repeats. The reference's
  unversioned external Yarn deduplicator has not been asserted equivalent.
- On the independently built public-policy lane, exact commit table
  produced 28 comparisons; typed post-update policy produced 64
  comparisons on both original public files, including the Pi YAML
  document marker; the worker execution count remained zero. The pinned
  replacement catalog produced 4,848 native decisions against the
  original and canonical configs with zero unexpected differences and
  11 tamper controls. It supports 135 reviewed canonical literal rules;
  the ordinary update conflict and unsupported replacement operations
  are held. No replacement rename, permission transfer, actual PR
  creation or worker execution is claimed.

The formerly red hosted Reference verify and coverage jobs were
subsequently successful on fixed main
`1e3f63cdaddf1ec9345cff2bb4d536827276363194f2a8a88221359c9d135bf7`
([Reference #78](https://github.com/mkusaka/renovo/actions/runs/52974372084)).
The achieved coverage was 92.83% lines, 94.29% functions and 90.03%
regions, above the retained floors. All 18 standard Kani harnesses
and the separate preallocated-pair harness passed, as did the 14
Verus specifications. Its [candidate build #74](https://github.com/mkusaka/renovo/actions/runs/52974372102)
passed actual x86-64 and AArch64 native package construction and
new interruption/restore checks with GLIBC 2.39 maximum and no DT_RELR;
manual external-signing stages remained unperformed.

New independent production-oriented Loom pressure models exercised
8,843 finite histories total (8,465 scheduler and 378 supervisor/output
CAS cases); the exact production modules were used in the documented
bounded models. Three Miri tests at three interpreter seeds passed all
nine isolated concrete executions. Both the hosted old and newer local
Z3 solvers passed the current 15-model suite with 123 unsatisfiable
counterexample obligations and 93 satisfiable controls. The additional
Go model is an abstract ownership/receipt history model, not an operating
system, registry, parser or cryptographic proof; a general string-order
proof was not established. See [the proof ledger](../verification/README.md)
and [the SEC evidence map](../verification/boundaries.md).

The b5a8606 and 1778052 distinct exact source packages also completed
20 local selection/upgrade/rollback cycles using 16 reviewed public
input pairs. There were 960 fresh checks, 40 overlapping checks, 60
verified selections, and 320 exact upgrade and 320 exact rollback
comparisons; no descriptor drift or remaining direct children and
both approved archive/binary/source identities remained unchanged.
The median cycle duration was 5,940.384 ms. This strengthens local
technical recovery, not a production entitlement or external attestation.

Continue immediately with four execution lanes. Remaining ready work
includes broader stable and non-stable versioning comparisons, the
original public replacement manifest and abandonment projections, Maven
and Gradle release-age and stale-response recording, Terraform mirror
artifact reconstruction, and the additional standard lock-file ownership
guards. The latter guard investigation has identified ordinary paths
needing independent verified-artifact protection; keep those provider
publication paths held until tests pass. General custom lock locations,
complete original policy execution, all provider/platform capabilities,
and representative measured performance and isolation remain incomplete.
No acceptance phase is closed by these results.

The full 1,617-test executable was also independently replayed with the
fixed original/synthetic policy inputs: 28 commit-table, 64 typed
post-update, 4,848 replacement decisions (2,304 deliberate holds and 11
tamper probes), 21 pinned ecosystem and 42 native explicit/raw comparator
decisions, the exact npm 11.21.3 lock-only/frozen proposal and four Go
SDK lock checksum results all succeeded. All action pins were retained
under the existing seven-day Pinact cooldown, checked comments matched,
and the 45 named review steps and shell syntax passed. The final-tree
hosted workflow and local native SDK/Yarn comparison are distinct gates. The full
executable also repeated the nine .NET SDK reference/frozen locks, four
exact native graph bytes/frozen restores, ten old leaf holds, three stale
graph holds and one changed-graph hold; and five Yarn byte previews,
five repeated no-ops/empty replans, and two unsupported graph holds.
All eight selected independent comparison drivers completed successfully
at that exact executable hash.

### Third continuation cross-Python fixture repair

[Branch CI #214](https://github.com/mkusaka/renovo/actions/runs/52977174577)
passed its Rust and native preview/package checks, then genuinely failed
one of 808 Python tests. The Yarn synthetic receipt fixture generated with
Python 3.12 used gzip header OS byte 3. Python 3.13's zero-mtime compressor
used byte 255. Holding the full compressed payload constant and changing
only that byte reproduced the two observed SHA-1 identities exactly:
`2275a8f1e403f5263c004b4d7cbb77d84d5f6c15` and
`17e25631a38fd02ef2f386138992d8d785d94d96`. The archive's decompressed
contents were unchanged. The loss was in deterministic synthetic fixture
generation, not a changed production artifact authorization.

Normalize that fixed test-fixture header explicitly and retain the
checked-in capture and all receipt/archive/digest assertions byte for
byte. The three targeted tests passed on both Python 3.12.16 and
3.13.5, including an independent mocked input carrying the alternate
header. The corrected tree then passed **809/809** Python 3.13.5 tests
with zero failures or skips. The tested Rust production, tests and lock
objects are unchanged. A fresh hosted CI run of this corrected revision
is still required to evaluate the previously skipped downstream gates.

### Fourth continuation engineering evidence

The integrated official stable production source and Rust tests were
verified at these immutable object identities:

- `src`: `53881f037644ead34a0cb05a965f53dff0e3bfb5ce0843e432c89d00baa53ed3`
- `tests`: `05ebad4dfb373291d74d5b06adadf3a12e709064b3dfb0c3421f1642f244dcc1`
- `Cargo.lock`: `2fc91ddeb690cbdcfc79cb0c2e45b711d1265f7c5dd56077e23163667efed37b`

All formatting and all-target/all-feature Clippy checks passed. The
full Nextest suite passed **1,641 tests across 177 binaries**, with 34
environment-specific skips kept separately. Doc tests had zero cases.
The system Python 3.13.5 suite passed **823 of 823 tests**; the provider
inventory and dependency review remained valid. Subsequent registered
proof and metric evidence changed no production/Rust test object.
The exact development executable SHA-256 was
`07d9ecfccb9c5cbf0a8bce2479f3c010d37e5250dde7865e0725e2172ad5f67d`.

Eight independently exercised comparison drivers on this exact
executable all completed:

- 54 pinned-source / 104 native explicit or raw-default stable literal
  comparisons across Cargo, Ruby, PEP 440, Maven, Gradle, fully versioned
  GitHub Actions and explicit Go module comparator modes. The preceding
  21/42 Helm, Terraform and NuGet comparisons also remained exact.
  The capability ledger currently lists 16 separate explicit modes out
  of the 58 pinned versioning identifiers; each is a bounded grammar
  slice, not full comparator coverage.
- Ten original/changed synthetic Maven and Gradle release metadata
  scenarios, 30 candidate age decisions and 40 decoder/plan views were
  identical to the fixed reference, including the time boundary on
  both sides, missing/future date and older response content. No
  external HTTP requests were made by the fixture. Release timestamp,
  response observation/freshness and real hosted service behavior are
  distinct; no untested cache freshness claim follows.
- 28 independently compared replacement manifest previews with 14
  deliberate holds and no writes; 580 abandonment metadata decisions
  across two original public and seven synthetic configurations, with
  zero differences and no dashboard writes. The original full
  configurations are not promoted to globally executable.
- Fixed official Terraform 1.17.3 independent filesystem-mirror locks:
  seven generated and seven repeated, three exact native proposals
  with three repeated verifications, three stale and three ordinary
  holds, three empty replans, and the incomplete-platform refusal.
  The comparison uses inert generated provider archives only.
  Registry-origin metadata, general multi-module restoration and
  actual provider execution remain outside this verified scope.
- NuGet SDK 10.0.405 leaf regression: eight independent locks, four
  exact byte/frozen restores and eight deliberate holds.
- Pinned npm 11.21.3 lock-only regression: two native advisory selections,
  exact proposed normalized lock bytes with unchanged third record,
  frozen synthetic installation, stale receipt refusal and two empty
  advisory replans.

The ordinary write boundary now holds direct known solver artifacts
and custom hashed requirements edits, without widening any specific
verified artifact path. Terraform and standard/named NuGet lock
custom edits and unexamined restored candidates are held. Gradle
keeps the explicit independent paired local branch transaction while
holding generic staging/recovery where its receipt cannot be verified.
The stable target regression for Gradle covered 28 tests and the
Terraform/NuGet guard and legacy regression 47 tests, each with its
known environment skip; the full integration above retained all
existing verified behavior. General arbitrary custom lock locations,
additional manifest-companion guards, and genuine resolver
transactions remain open.

The new direct production abandonment arithmetic proof verified one
full-width bounded Kani harness with 85 checks and zero failed checks;
the existing stable compiler remained unchanged during the separately
verified optional exact Kani archive/cache use. The independent
npm receipt/span and Terraform platform coverage models were checked
with both Z3 4.8.12 and 5.5.0: 17 models, 155 unsatisfiable
counterexample queries and 106 satisfiable controls per solver. They
are abstract proofs of the documented preconditions and invariants,
not proofs of all Rust parsing, archive bytes, network authorization
or operating-system isolation.

The paired performance record is between Renovo builds b5a8606 and
1778052, not against Renovate. Initial identical-input four-way mixed
throughput fell from 107,827 to 83,103 updates/s, while serial
performance improved. The separately balanced eight-round retest
did not reproduce that aggregate regression (183,607 to 192,509
updates/s), and a twelve-round isolated same-case four-way retest
also improved aggregate throughput (90,825 to 114,130 updates/s).
The latter paired batch wins were six of twelve and CPU was lower
in five of twelve; a uniform optimization was not demonstrated.
Peak memory stayed 12,800 KiB per child and 51,200 KiB summed peaks
in the isolated test. See [paired raw evidence](benchmark.md) for
the exact input/report/binary digests, wall/CPU, memory/observed
child-time and scheduling caveats. The initial signal and its
counterexamples remain visible. AC-15 remains open pending the
representative final product and reference-environment gates.

The wave-three corrected branch
`e655d34ea7800e1e4cbc9ab065bb2478751e18311cffd92222aaf9b5f588e1d1`
passed [CI #215](https://github.com/mkusaka/renovo/actions/runs/52978874512)
including the earlier red Python test and subsequent real hosted
worker checks; the correction was advanced to main by a verified
fast-forward from the previous main. Its new main-only SCM, Reference
and native preview runs remain separate exact-revision checks.

Continue the four implementation lanes. Next ready work includes the
already independently proven Gradle flags and source-bound typed
reviewed projection, real offline complete-wheel Pip hash-set
proposal, GitHub Actions observed floating-label versioning
compatibility, and additional Python/Composer/Helm artifact ownership
guards. The pinned original best-practices applicability audit covers
the actual locked declarations and workflow observations; conditional
source URL rules and unresolved applicable effects must be explicitly
accounted for before any full-policy claim. The full P0–P17 scope
remains no-go, including general feature parity, exact production
isolation and representative performance. External human-only
publication/signing/deployment is excluded rather than performed.

### Fifth continuation: bounded policy, versioning and artifact evidence

The fourth continuation's exact GitHub verification candidate
`3da816c0241d171aa2363a84689b41e66c67c53b02dadd2b0774f81a85ea9986`
passed [CI #217](https://github.com/mkusaka/renovo/actions/runs/52981016227)
with all 1,641 selected Rust tests, 34 recorded skips, 823 Python
tests and the later native worker and interruption gates. The
candidate tree exactly matched local
`365f3edc04f65c1fb4850b99efaf5239be6c34297cd795f62ea4acdb30999fcf`.
After checking the previous main, common ancestor and ahead/behind
counts, it was advanced to main by a non-forced fast-forward and read
back at that exact revision. New main CI, Reference and native
candidate workflows remain distinct checks.

At the fifth continuation's local reviewed production revision
`08dd150c` (before independent documentation/oracle/proof additions),
official Rust 1.101.0 targeted Nextest passed 121/121, with four
environment-dependent skips, and targeted Clippy denied all warnings.
The fixed native debug binary has SHA-256
`46db3c448e215d4265c7a4dd00d84d99f9a6d34c320c01060fb02a9cac6954b9`.
The initial targeted run caught two failures: a standalone provider
edit would have accepted different precision, and the new regression
used the non-major group name for a major update. The new provider
scope preserves the original standalone guard and restricts an exact
observed precision increase to reconstruction of a trusted selected
plan. The corrected regression uses the actual major group and the
entire target set was rerun, not merely the formerly failing tests.

With that fixed binary and the pinned reference:

- Floating action tags: 22 upstream scenarios, 36 native matching
  explicit/default profiles, eight intentional whole-plan holds
  (precision reduction or mixed tag labels). Existing bounded
  seven-mode and three-mode suites retained 54/104 and 21/42 exact
  upstream/native decisions. The full versioning module and
  digest, mutable-tag and timestamp assurance remain separate gates.
- Gradle name projection: 11 scenarios, two accepted comparisons,
  nine deliberate incomplete/deprecation holds and 11 raw inventory
  matches. The new trusted typed release report compared 18 profiles,
  52 release decisions and seven reviewed eligible releases; twelve
  profiles remained intentionally incomplete. The Maven/Gradle age
  regression retained 30 candidate and 40 decoder comparisons across
  ten scenarios. All differences, writes and external requests in
  these independent fixtures were zero. Trusted observed response
  age is enforced, not a proof of real network/cache freshness.
- Pip reviewed artifact set: four original spelling/canonical
  extraction declarations, one exact proposal, one stale refusal and
  one empty replan. The CI wrapper verified official wheel sizes and
  SHA-256 hashes, bootstrapped disposable Python 3.12 with exact pip
  26.3 and uv 0.13.15, and ran six inert offline platform downloads
  with exact hashes plus two rejection controls. Real uv reproduced
  stale manifest-only lock rejection, generated each independent
  version with three wheels, and repeated the locked operation.
  The combined binary accepted review-only planning and withdrawal
  and held ordinary patch, hidden branch, staging and stale restore.
  No candidate-package install, build, registry request or publication
  occurs. The older hashin behavior and artifact completeness of a
  real release server remain unverified.
- Ordinary Composer, Python and Helm solver companions now retain
  read-only observation while holding stale manifest-only writes,
  including hidden committed inputs. The dedicated target passed 22
  tests and retained one known environment skip; general solver
  regeneration is not implied.
- The fixed best-practices audit uses the original ESLint and Pi
  policies and actual locked declarations. All 20 public exact-current
  registry metadata observations were one-version anonymous responses,
  digest and identity checked; only the normalized source information
  is in the fixture. The audit independently compares ordered preset
  applicability, including uncertainty from absent package/target
  source metadata. Unintegrated PR metadata/commit semantics and
  source-conditioned rules remain open, as do full ordinary
  candidate/group/lock/lifecycle reconciliation. The audit does not
  confer execution authority.

New direct production Gradle Kani harnesses succeeded on release
conditions (0/139) and full-width calendar safety (0/185, one
unreachable check). Full symbolic semantic equivalence of the
calendar conversion timed out; no counterexample was reported, and
the property has not been proven. Separate abstract Pip hash roster
and scoped-grant/one-shot lease models succeeded on both old and new
Z3: 19 models, 204 unsatisfiable counterexample queries and 125
satisfiable controls per solver. Actual operating-system isolation,
credential handling, network/TLS and serializer correctness are
outside the corresponding abstract assumptions.

Keep all four implementation lanes occupied. Finish the complete
official integration run including every reference and worker gate,
continue actual locked-version Node policy, Cargo/Bundler ownership,
remaining original-policy effects and provider capability gaps, and
preserve the new unresolved calendar proof rather than counting a
timeout as success. The overall acceptance decision remains no-go.

#### Fifth-continuation complete local engineering gate (hosted/reference pending)

The first full Rust integration at `83b578e3` passed 1,671 of
1,672 selected tests and exposed one obsolete mixed Cargo/Bundler
manifest-only patch expectation. The correction requires that ordinary
patch to fail with exactly the scoped paired-lock diagnostic and no
stdout, while requiring the real artifact-reviewed branch to contain
exactly all three reviewed manifest and all three reviewed lock changes
and preserving the original partial, dirty-index, recovery, idempotent
and ref-safety trials. The corrected official full run at
`44435f8eee7ed65c37cb8a923cd89e4f82ae4ab888601b672209d3f6e7926d74`
passed **1,672/1,672**, retaining 34 documented ignored/environment
skips. All-target all-feature Clippy denied warnings, fmt and the
doc-test command passed (zero doctests). Production and test Rust
source and both lockfiles are unchanged by the subsequent reference
fixture/diagnostic and evidence-only corrections.

The full Python run also caught two applicability reference-only
files placed in the installed preview rollout pair directory: eight
recovery/promotion tests correctly refused the now-unmatched reference
files. The files were moved, byte for byte, to their own audit corpus,
preserving the existing strict nine-pair inventory/commitment checks.
The targeted rollout and applicability checks and the full fixed
source trace of 144 observations passed. The final system Python
3.13 suite passed **842/842**, including the Go/Cargo/Bundler/Ruby
public replay repairs and strictly bounded failure reporting. Official
dependency review and generated capability ledger verification passed.
Concrete replay now also exhaustively checked 2,987,160 in-domain
calendar midnight inputs, rejecting invalid dates and comparing the
2,932,897 valid dates to an independent calculation; complete symbolic
date equivalence timed out again and remains unproved. No solver
timeout or skipped test is counted as a pass.

The exact main's earlier Reference #79 and #80 compare failures were
reproduced in the Go public corpus and both Git branch replays. The
corrected fixed-input wave3/wave4/wave5 stages preserve the old native
plan digests and verify every properly held ordinary operation, actual
permitted branch, provider audit and exact recovery state. The later
Ruby control preserves both the nine proposed manifest edits as an
unlocked positive and the real paired-lock hold on the original
locked snapshot. The final corrected wave5 public replay passed all
27 stages; earlier 24/27 and 26/27 red evidence and exact held/allowed
counts remain in [the recovery ledger](recovery.md).

Reference #80's other actual failure was
`ecosystem_literal_more_oracle.py`. Local pinned source and exact
wave4 debug binary returned 54/104 successful comparisons with both
Node 24.24.0 and the official hosted Node 24.22.3 (archive SHA-256
`4f2b175a6d53a5c617a80dba2676238a0688cef28c6da4eba35c7d844e66fcfb`).
The exact fifth-continuation optimized binary with Node 24.22.3,
pnpm 11.29.1, isolated HOME and explicit reviewed reference inputs
also passed 54/104, and the floating action fixture passed 22/36 plus
eight deliberate holds. This does not identify the earlier hosted
failure's cause; the private-output-safe reference driver now reports
only allowlisted numeric phase/case or stage IDs on failure. Full fresh
local reference replay is running, and the subsequent exact hosted
reference must confirm that actual red is resolved.

Official stable Rust 1.101.0 and mold produced a separate path-remapped
x86-64 release from the corrected production revision. The independently
checked local package result is:

| Artifact | SHA-256 |
| --- | --- |
| Debug native executable | `7572c6b9d17152e7b2305d8cb36bc401dfe96026061c069d4d0f3e2e2db6013d` |
| Optimized native executable | `9bda08bd7f724722353dd4a6b8f8ae9051863b5a6e45cec7bdfd8ad55597f81f` |
| Native archive | `e7be4ae9caddd1fa65ef65d9ab8b1131769c187e25c8ad0ad6060af239c81c84` |
| Common SBOM | `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40` |
| Group benchmark helper | `6181c13a48e6b16a92102efb3690d73ecc110b9e24eb284b0d3f7f1abfbcdb54` |
| Actions history helper | `16ba1b9ffd7f85facd4a63375400831f6cc9c7853404c887bedbc41a2501eb3d` |
| Provider memory helper | `a50ddf819cb1e1dfe0f1ce51475fbd4a43c4739d940deea54b4c55e9af03753e` |

The package check passed. It is an unsigned local preview, not a
distribution or new external deployment. Do not confuse this fixed
source check with the previous same-revision hosted x86/AArch64
receipts. Next continue exact candidate hosted inputs, current
optimized recovery/paired performance, all open provider, policy,
artifact, authorization and representative final-product gates.

#### Sixth-continuation independent and integrated targeted evidence (full gate pending)

The exact fifth candidate `dec3952b87329165a1797f43305807dd8c510a98feb404c8ff00ad348aae3eb3`
[CI #219](https://github.com/mkusaka/renovo/actions/runs/52987203176)
passed all candidate test steps (1,672 Nextest, 34 skips, 842 Python,
real OCI/paired/offline worker and native interruption/restore checks).
The branch's main-only SCM observation is skipped as designed. Main
promotion and its separate Reference comparison are not implied by a
candidate green. The fresh local optimized fixed-reference run is still
active, with the earlier 54/104 literal stage and its successors passed
through the later public policy observations so far; the old hosted
Reference red is not relabeled.

The sixth integration at source
`256efe1b774258ee79669d9b953319b9baae1613d62d10f1275f18e9cef024b9`
passed official stable Rust 1.101.0 targeted **603/603** (13 retained
environment skips), selected all-feature Clippy without warnings, and
produced an immutable debug executable SHA-256
`fde264aa79f32eec8de4bccc1f3bfd18e6514ad2c709150b1c1e465b8cceda07`.
With pinned Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`,
Node 24.22.3 and pnpm 11.29.1, its separate observed comparisons passed:

- Canonical Composer, Bazel module and generic Devbox: 30 actual
  upstream lookups, one upstream invalid-value/no-current skip, seven
  source identity profiles, 60 native explicit/default matches, 25
  exact manifest transformations and six deliberate unsupported holds.
- Maven/Gradle numeric coordinate width: 19 source lookups, five
  primitive comparator observations, 48 native matches, 25 exact
  transformations and ten explicit ambiguous precision holds. Fixed
  Maven/Gradle release age including the 99/100/101-second boundaries
  and old observations: 30 candidate/40 decoder comparisons, zero
  differences and zero outbound requests in that oracle.
- Reviewed actual Pi `@types/node` lock-based Node extension: declared
  `^26.6.11`, verified installed `26.6.12`, 32 source/native comparisons,
  two intentionally distinct raw pre-pin cases, zero group differences;
  legacy Actions floating tags 22/36 and eight held cases.
- Composite finite review: two original public profiles, ten scenarios,
  14 selected patch members and 28 negative controls. All compared
  policy fields match; both unknown-source unions contain 462 possible
  rule identities, not observed matches. Full repository/config/actual
  branch/worker authority remains false.

The E independent verified single-project NuGet receipt-bound restore
(including --branch --restore with SDK 10.0.405: four exact local
branches and four exact recovery restores, idempotent retries, held
generic stage/restore, original hash/lock checks) and four additional
solver-artifact owner guards passed 58 official selected tests and
Clippy. The independent Bazel sibling registry metadata guard passed
36 more targeted tests and Clippy before integration. These support
narrow reviewed local operations, not general solver, registry or SCM
production completion.

The immutable-snapshot Cargo root/NuGet project success memo retains the
same validation and failure semantics; the new direct tests exercise
root and per-exact-project/snapshot boundaries. Its independent model
adds 18 obligations and seven controls (both fixed Z3 versions: 22
models, 271 unsatisfiable counterexample queries/154 satisfiable
controls). A paired performance result for the exact pre/post source
remains open; do not claim a measured speedup yet. Direct production
Kani GHA, shared Node LTS and Composite conditions passed 0/400,
0/133 and 0/39 reachable failures respectively (the first two each have
one separately reported unreachable check). Actual source/CLI,
abstract models and production-bound proof assumptions stay separate.

The full sixth official Rust/Python/replay/release gate is now active.
Open first-class gaps include actual Elm compiler and full declaration
inventory, Unity editor version/revision identities, Conan recipe
identity, raw pin/replace transitions, broader mixed update groups,
artifact verification and the target representative performance
measurement. The overall acceptance decision remains no-go.

The complete local sixth Rust/Python engineering gate at
`f81676ba8b53bce4eb5e751636441ee5020374fbff19755379338e7235b95783`
passed official all-feature **1,712/1,712** Nextest tests across 185
binaries (34 retained skips), all-target Clippy, fmt, dependency review
(95 application / 98 fuzz registry components), doc tests (zero), and
**847/847** system Python 3.13 tests. Every configured concrete proof
replay passed, including the direct 2,987,160 date-input calendar check
and GHA/Node/Composite pure-condition replays. The fixed debug executable
SHA-256 is `6b579c93f20f6f81a3c7b70597900e4a045ada33f0b41df4f91a60347ea74ab5`.

The fresh fifth-continuation reference command hit its separate outer
1,740-second wall deadline before the final `public_replay.py` result.
The 153-line pre-timeout stage log (SHA-256
`905d60f14f39768c3b7a3e374e8e922cc41966e7ecf830ededf8d6b3846abfc7`)
reported all preceding comparisons successful, including the two older
hosted failure locations' first literal comparison and the public
policy tail. There is no complete command success or recorded final
stage result from that timed-out run. The final 27-stage replay is
running independently with the already verified exact optimized fifth
release and same-source Actions helper on the fixed prepared reference
and corpus, rather than repeating the full preparation and all earlier
comparisons. The hosted compare job's outer deadline is enlarged from
30 to 60 minutes for subsequent expanded comparisons; every existing
stage, digest, test and per-stage failure remains required. This does
not retroactively convert a timeout or previous hosted red into green.
The change contains no production Rust or tool pin changes. Final
performance and full representative compatibility remain open.

The isolated final fifth optimized public replay subsequently completed
all 27 stages, exit 0, with exact same-source helper and fixed-input
report SHA-256 `59fa46c6e7d1a065aa59416dcd8cc59c61f50ce56bf2564de24cdc7914acbdcc`.
See [the separately preserved raw output and scope](recovery.md).
The validated fifth candidate was then normally fast-forwarded to main
`dec3952b87329165a1797f43305807dd8c510a98feb404c8ff00ad348aae3eb3`;
readback verified. New hosted #220/#81/#77 run results are pending and
must not be inferred from this exact local evidence.

The same official compiler, linker, release profile and private checkout
path produced an exact pre/post guard-memo pair. Pre source
`af3f98c03fb551970624f0c57b574c5764353531e9021ea7512babc231501ed4`
is a single-revert of the memo from frozen post
`f81676ba8b53bce4eb5e751636441ee5020374fbff19755379338e7235b95783`;
only `src/planner.rs` and the new `src/planner/unlocked_scopes.rs`
differ. Build times 3m42s (dependency cache cold) and 2m22s (warm)
are not an application performance comparison. Actual paired application
observations, kept separate from build time, are in the performance
ledger.

| Official native source artifact | SHA-256 |
| --- | --- |
| Exact pre-memo optimized executable | `55ca798a73c7ea8bf7167b93fd628a251d7e02722e34b38ee5b29a28f54cac67` |
| Frozen sixth optimized executable | `ab5962d2c5df9e493a2f6a28273d93733b9c79644cd95bf9fc914f4a110eeca9` |
| Sixth x86-64 preview archive | `7b8d4c4ecb06fa632ae429a0b36945f91504a8edd64de2174bbff5a6532c8cd3` |
| Common lock-derived SBOM | `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40` |
| Frozen group benchmark helper | `28dbdaa6ed8beabc72458d529909efb79823230d0d8a65bab883e9c0f7b3d881` |
| Frozen Actions history helper | `7e81ebe4e12e373b9b203cb784761bc641b661800a4fca18103e48d357d0d82c` |
| Frozen provider memory helper | `4a856519d1d7742fc0feee93b981e6914b68cef71e57681bde61da846845dacc` |

Path-remapped package verification, SHA256SUMS and all 21 fixed preview
observations passed. Local publication rehearsal, self-host inventory and
actual debug/optimized peer comparison passed (two directions, 125
manifest edits and 88 registry pages per direction). The actual sixth
package interrupted replacement exited 72, rejected wrong approved pin,
restored the approved original, retry did not rename again, and source
artifact bytes remained unchanged. Exact recovered mixed report SHA-256
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`.
This remains a local unsigned native artifact, not a hosted paired
architecture verification or a signed/production deployment.

The exact sixth optimized executable `ab5962d2…` also repeated the eight
new/changed reference gates with the pinned source and independently
identified SDK: literal manager 30/60, coordinate width 19/48, Maven/
Gradle age 30/40, reviewed Node 32, finite Composite 10 scenarios / 14
selected / 28 negative, Actions floating 22/36, the previously red
more-ecosystem 54/104, and actual SDK 10.0.405 all four NuGet reviewed
local branch/recovery pairs and retries (eight independent locks,
four byte matches, four frozen repeats, generic stages/restores still
held). The separate current optimized public replay then passed all
27/27, exit 0 in 229s with its matching source-built helper; report
SHA-256 `52cbcba7b8de4b99a463f71ff5de8687ac3dbb3aef77207ea8ffef22910ea2c1`.
This actual local replay included both Git object formats and the fixed
native budget gate; it was not a quiet or whole-upstream runtime
comparison. See [recovery evidence](recovery.md).

The [quiet same-source memo benchmark](benchmark.md) retained identical
all five positive reports and all six intentional denials. Cargo dense
439.47→238.44 ms, dense with unrelated files 456.84→240.76 ms,
compatible/no-edit 243.95→6.23 ms; NuGet dense 49.54→6.87 ms and
32-project case 35.83→9.22 ms. Observed peak RSS in these lanes was
12,288 KiB for both artifacts. These are controlled internal pre/post
memo observations, not full Renovate parity or a general throughput
claim. The broader wave2-to-wave5 internal large four-child comparison
again observed lower aggregate throughput (−22.09%) and higher CPU
(+22.83%) and p95 (+79.71%); the first candidate batch accounted for
that aggregate signal, with the remaining three batches faster in
aggregate. All samples remain in the ledger; the reproducibility/cause
and genuine equivalent-scope upstream performance comparison remain
open.

The new fifth main [CI #220](https://github.com/mkusaka/renovo/actions/runs/52991665526)
completed both test and SCM observation successfully. The independently
observed [native candidate #77 ARM64 job](https://github.com/mkusaka/renovo/actions/runs/52991665671/job/164075517739)
actually failed at Nextest, while its x86-64 sibling succeeded. That
ARM64 run stopped after 1,098 passes, one failure and 573 tests not run
(with 34 skips); it is not a green native pair. The actual failure was
`pip_hash_set::canonical_package_identity_preserves_display_and_exact_non_target_bytes`
writing the 9,369-byte request to a deliberately unsupported branch
command that exits before reading stdin. The OS reported `BrokenPipe`
in the test helper. Independent fixed binaries for both fifth and sixth
sources reproduced the old write-after-exit failure deterministically,
and null stdin retained the exact unknown-command denial and no file
writes. The narrow test-only candidate retains the successful/real
review helper's strict write checks and requires the unsupported command
exit 1, empty stdout, exact usage diagnostic and untouched root.
The candidate's official selected test is pending; the actual ARM job
remains red until independently green on the corrected revision.
Reference #81 verify/fuzz/coverage were observed green, but compare
remains in progress at this observation; no whole Reference pass claimed.

### Separately landed portability repairs and focused repeat

The subsequent actual Reference #81 comparison failed only phase 1
case 22 of the fixed `ecosystem_literal_more_oracle.py` Maven fixture;
the actual hosted public replay was 27/27, while verification, coverage
and fuzz were green. The narrow test fixture's omitted Maven POM
HTTP observation was reproduced with the exact pinned source: a synthetic
200 preserves the approved two upgrades, 404 removes them, and 403
preserves them. An unexpected POM request or an unobserved positive
probe now fails the fixture. Exact Node 24.22.3 fixed source 54 original
cases + three POM controls and native 104 matches passed; 21/42,
19/48 coordinate-width, 30/60 literal-manager and 22/36 Actions
shared-probe comparisons also passed. The selected Pip test repair
passed official Nextest 4/4 without skips and focused Clippy.
Both repairs were independently fast-forwarded, with exact readback,
to main `0a020ec5bb201265262bb28759f61500bd8ae41b08fc204e35bb42b8b5a9f604`.
See [portability repair](reference-portability.md). Actual new ARM64
and Reference reruns remain pending; no hosted closure is inferred.

The 12 balanced pair large-four focused repeat kept all 48+48 exact
reports: throughput -5.99%, CPU +2.27%, p50 +6.06%, p95 +17.12%.
The severe first-batch aggregate magnitude was not reproduced; the
mixed-colocated/sparse CPU and tail residuals, order sensitivity, and
absence of a whole-upstream performance comparison remain open. The
[raw evidence and all strata](benchmark.md) remain available.

An additional exact fifth-to-sixth native package rehearsal passed
five complete cycles (240 fresh planners, 80 identical upgrade and
80 rollback results, ten identical overlaps, 15 verified selections,
FD count unchanged at four, no remaining children or scratch files).
This independently documented local unsigned artifact test is not a
hosted or signed deployment; see [recovery](recovery.md).

## Local AC closure evidence checkpoint (2026-12-31 20:09 UTC)

Overall remains no-go. **15 rows remain Open; three have exact local
criterion-level evidence and await the final integrated main revalidation.
No row is represented as finally accepted or production-authorized.**
A later source or contract change invalidates the affected local evidence
until its gate is replayed.

| AC | Local exact acceptance evidence | Required remaining integration gate |
| --- | --- | --- |
| AC-02 | [Actual independent provider/plan contract replay](provider-interop.md#ac-02ac-06-independent-contract-checkpoint), source gate commit `09b288da84bcb65cf09950062cbab1d2f47e217af85d6b1d3a1f830867825992`: schema1 plan exact repeat bytes, two identity-bound edits and empty replan, strict18/boundary16 wire exchanges, six invalid version/identity rejects, two opposite independent peers, drift and unsupported provider config hold. Actual corrected full Rust 1863/34 covers native/Rust client/process tests. | Checked normal FF of this source and its exact final main Reference/CI success; repeat upon any contract change. |
| AC-06 | Same exact provider replay, independent contributor peer/registration path, `provider_inventory.py` and capability ledger matched without changes, locked dependency review95/98 and native CLI with cleared environment. Contributor guide and mandatory reference replay connected by the same commit. Scope completeness of each upstream provider is still AC-10. | Exact final main reference/CI and contributor replay; no unapproved executable discovery. |
| AC-12 | [Actual fixed upstream inventory and disposable pin revert](upstream-review.md#reproducible-inventory-refresh-and-exact-local-revert-gate-ac-12), gate commit `26e30a4f614f86c0a51b56f5f58577dbbe72e813cfa19bd580c18191259ba05c`: pinned4865/candidate4869 complete tree projections; exact ten changed module/shared roots and three inputs, 12 affected routes; actual two-file disposable pin update and normal revert restored exact original tree; 14 upstream, four route, seven drift tests including corruption controls. Actual final optimized public migration43/63, two unchanged held original policies, and age migration69 decisions zero unexpected differences with four explicit skips. | Exact final main CI/Python, migration/reference replay and unchanged production pin. |

Latest observed current main `f1915417f77654681cc651ac5e33bb8f337c2c7b678eb1f18a6d7ba7a81329b9`
was one normal ahead3 fast-forward at 20:07:35.229 UTC after all three
exact branch CI gates, with no intermediate main. The previous actual
Reference failures at urgent and PM were retained: obsolete public branch
expected successes contradicted the intentional Node known-owner stage/restore
hold. The repair was observed locally nine public fixtures per SHA-1/SHA-256,
32 expected holds and seven stageable workflow/Go branches per format, and
the exact repair candidate CI passed 1815/34, Python888 and actual package
recovery. Latest repaired main Reference/native/CI remain independently
monitored and not assumed successful. All 29 later candidate trees were
locally and remotely reparented without dropping commits; old/new complete
tree differences comprise only the four repair files.

Integrated local repair-preserving source `0db511b94dfb25358bcdb0ee65ab2c68f0b4397b1ca0ad89491e6864721e6a26`
(optimized binary `c5628edbf92aa0283f203334a21a131f5ecf59f5b2db03ceb7dd511cd4c10c39`)
passed official 1863/1863 +34 skips, all-target/all-feature Clippy,
fmt, doc target zero, exact source production equivalence across its repair
reparent, and full repaired Python912/912. The first full attempt passed the
Rust tests but hit a single items-after-test-module style lint in the
maintenance joint adapter; moving only items before tests and repeating
the complete gate succeeded. The three optimized example helpers were
built separately. New local AC scripts were actually executed after that
full Python gate and are registered for subsequent revalidation.

### Ordinary independent candidate checkpoint (2026-12-31 22:15 UTC)

These results are against exact independent candidate `872beace…` (local
`3bdf559b…`), not a main acceptance. See the [actual integrated source and
native replay ledger](progress.md#2026-12-31-2215-utc-independent-ordinary-exact-integrated-gate).
No status above is upgraded by this checkpoint.

| AC | New actual ordinary evidence | Remaining acceptance condition |
|---|---|---|
| AC-00 | Full official all-features 1893/1893, 34 documented skips, fmt, strict all-target Clippy and docs passed. Prior exact candidate coverage passed 87.51% lines/88.78% functions/84.97% regions. | Latest exact coverage failed before aggregation (existing instrumented test reported unavailable). Remains open; thresholds unchanged. |
| AC-01/05/07 | Fresh pinned source full original two trees, 50 declarations/41 eligible/9 skips; six fixtures exact 202 flattened and79 branches/168 members with observed collisions, pending order and literal outcomes. Separate known historical release case exact source/native. | Complete generic configuration/range/template/calendar/workspace and actual registry/worker behavior beyond these finite witnesses; full required reference chain and intentional differences. |
| AC-08/09 | Actual scoped local components Pi3, ESLint2, ESLint9+observed checkout identity, exact historical old/new archive-bound Yarn leaf read-only graph; validated finite UV/Bun/Cargo/npm/Helm local routes and existing independent SDK references. | Whole original artifact solver/post-update, complete provenance and remote test-target lifecycle; original Docker literal source failure and worker holds. Separate new Bundler checksum fixture fails with pinned 2.6.9 in its closed network; existing hosted UV namespace unavailable. Existing Gradle SDK leg not yet demonstrated (portable exact-tool independent comparison pending). |
| AC-10 | Existing provider capability ledger retained; new finite ordinary source/graph components have exact fixture evidence and unrelated inputs preserved. | Full 124/86/58/11 capability scope rather than names or isolated finite examples. |
| AC-11 | Actual three disposable original graph-backed local lifecycle receipts: exact local candidate trees, repeat/start/stage/withdraw/restore; Pi scoped ordinary lifecycle decisions and idempotent dashboard matched. | Original complete worker and platform lifecycle in authorized disposable targets, all policy options and no duplicate external effects. No actual remote authorization asserted by local evidence. |
| AC-15 | Same-output ordinary multiple-manifest path early comparisons replicated; four large 512-update cases improved substantially and single-route second comparison approximately unchanged. | Small-case latency/order effect unresolved; separate candidate and complete requirement’s cold/warm/mixed, child/cgroup and I/O suite pending, no universal improvement claimed. |

The earlier independent stopped work remains incomplete and is not restarted.
External human operations remain excluded as separately documented; the
hosted UV environment decision is pending and no new environment was made.

### AC-02/06/12 separate local revalidation, 2026-12-31 22:26 UTC

Using the previously exact locally optimized `3bdf559b…` binary SHA
`5aac22a1…`, and unchanged documented ordinary provider/inventory scripts,
actual `contract_acceptance.py` exit0: 18 wire exchanges,16 ordinary boundary
exchanges,6 identity/version rejections,2 independent peers,3 exact plan byte
repeats,2 exact patch files and empty replan, fixed plan digest
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`.
Offline `provider_inventory.py` and `provider_capabilities.py` exited0 without
changes. The ordinary dependency metadata command initially returned2 outside
the required toolchain environment; re-executed using the pinned stable
Rust and offline Cargo configuration it exited0 (95 normal/98 fuzz package
identity/license declarations, without executing fuzz). Source inventory and
contract remain independent of the Renovate runtime.
Actual `upstream_refresh_replay.py` exit0: exact baseline4865/candidate4869
paths, ten changed module/shared roots, eight reviewed modules, three inputs,
12 affected routes, disposable exact update/revert succeeded, no real pin
change or upstream source execution. Separate public migration actual
43 snapshots/63 files, two original policy inputs semantically unchanged and
properly held. Fixed source/native age migration69 decisions,0 differences,
4 documented skips,2 explicit optional-policy differences. Original pin remains
unchanged. Actual raw outputs preserved in `docs/ordinary-reference-evidence/`
with `independent-3bdf559b-` prefix. These revalidate local portions of the
three independently scoped criteria; exact final main Reference remains
pending and statuses are not upgraded.

### Actual complete original common-current ordinary controller checkpoint

Exact original full source rosters were independently reconstructed and a new
bounded **read-only** native controller exercised in the original inert
fixtures: ESLint13 flattened members/3 source branches,2 actual checked typed
local receipts/1 explicit unverified maintenance hold; Pi7 members/4 branches,
1 actual checked typed local receipt/3 explicit unverified holds,2 maintenance
source proposals deduplicate to one exact pnpm lock owner. All source fields,
literal outcome, branch/member order, separate mixed observed checkout target,
quota/schedule/maintenance inspection and actual private ref roster matched;
HEAD/index/refs unchanged. Whole original incomplete artifact and every
unverified worker/Docker/regex row remain explicit holds, no real external PR
or dashboard write. Independent native actual2/2, nine ordinary frozen
positive tests9/9, strict Clippy/fmt passed (binary SHA `2d1eb26f…`). See
[exact original whole ordinary roster](original-whole-lifecycle-roster.md).
AC05/07/08/11 advance in this exact local component, but remain open for
actual original workers, registry/authenticity and whole artifact/controller
remote use. Separate trusted source UTC-hour admission behavior is still
source-only pending actual validation.

For original mixed checkout, official tree metadata and five bounded direct
public blob content reads reconstructed exact Git tree `307d33d1…` from
5,682 source bytes, each official Git blob hash and regular file mode matching.
The separate commit-keyed tar read stopped on a shape mismatch and remains
unverified; no archive retry or runtime executed. Raw direct source and
metadata receipts distinct from the prior observed tag/branch evidence;
no existing native review digest or false archive/runtime/worker/publication
flag changed. See [direct source evidence and tar hold](original-eslint-checkout-source-archive-design.md).
