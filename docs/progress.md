# Implementation ledger

See the [engineering acceptance register](acceptance.md) for final gates, active slices and excluded external human-only operations.

The release decision is **no-go**. Each row records a delivered slice and remaining acceptance work. A passing unit test only covers its stated boundary. The table includes work awaiting hosted validation. See revision-specific observations below for tested builds.

| Phase | Present | Remaining release gate |
|---|---|---|
| P0 | Rust 2024, unsafe forbidden, locked dependency inventory, pinned CI and LLVM coverage floors | Sustain coverage over successive releases and review dependency changes |
| P1 | Pinned inventory, six SemVer and six Docker controls plus the [extended Docker matrix](providers.md#docker-differential-replay), nine grouping captures, pinned schedule and package replays and nine public controls | Expand real reference corpus and baseline |
| P2 | Versioned provider messages, [full-width wire contracts](provider-interop.md), peer identity checks and one optional replay | Broader protocol language coverage and compatibility testing |
| P3 | Pinned complete private batches, one-shot job grants, manager-specific credentials, durable replay markers and TLS proxy tests | Deployment of private Unix channels, worker egress policy and registry-specific auth flows |
| P4 | FIFO admission, offline Podman workers, cgroup preflight, post-resolution event checks and private artifact output | Broader resolver matrix and production resource tests |
| P5 | JSON5 subset, ordered rules, preset snapshots, recursive regex and structural JSON managers and opt-in npm and release-age migration | Templates, JSONata and matching parity |
| P6 | Static provider trait, bounded v1 Rust client and Unix process transport | External runtime adapters and version compatibility |
| P7 | SemVer series, grouping, zoned cron, release age and [npm, pnpm and Cargo ownership controls](workspaces.md) | Shared-lock resolution, workspace edge cases and scheduling parity |
| P8 | Verified local branches including shared npm leaf updates, GitHub staging, read-only recovery and drafts | Artifact checks and conditional SCM writes |
| P9 | [Native literal readers and editors](providers.md), Yarn Classic and Bun verified leaf branches, Cargo graph edits and checked pip hashes | Broader native lock graphs and remaining priority managers |
| P10 | 117 matching manager names plus seven specialized adapters, 88 registry fixtures and scoped SCM snapshots | Broader real grammars, authentication, platform operations and behavioral parity |
| P11 | Dashboard approval presets, scoped checks and GitHub lifecycle reads | Live SCM enforcement and lifecycle parity |
| P12 | Verified upstream tree diff and [fixed affected conformance routes](upstream-review.md#route-changed-roots-to-existing-conformance-evidence) | Expand narrower provider coverage and validate reference refresh without changing the reviewed pin |
| P13 | Bounded libFuzzer campaign, properties and targeted scheduler, dispatch and output budget mutations | Longer sanitizer runs and broader mutation campaigns |
| P14 | Bounded scheduler interleavings, cancellation tests and Kani checks for admission under load, stream accounting and arbitrary two-permit refunds | Unrestricted concurrent queue histories and runtime checks |
| P15 | Planning RSS, [paired upstream grouping](benchmark.md#paired-grouping-worker-observations), latency gates and measured worker cgroups | Validate representative production workloads and aggregate memory under contention |
| P16 | Operator CLI, redacted inspection, shadow comparison, local Git rollback and checked native preview recovery | Representative automated read-only shadow, isolation and disposable recovery evidence; actual production authorization external to the engineering gate |
| P17 | Linux offline rebuild comparison, lockfile SBOM, pre-signing review and reversible activation | Automated supported-target package/reproducibility/provenance verification and upgrade/rollback; external human-only signing identity, publishing and production approval excluded, not passed |

## Decisions and experiments

The repository began with MIT licensing. Implementations use original code. The upstream pin binds the inventory and behavioral probes. A source count cannot establish behavioral compatibility. Captured comparisons must use the same snapshot and reference revision.

Use one immutable snapshot per plan. Returning file names and checked updates limits public output. Keep publication disabled until an independent validator can verify both manifest and generated lockfile changes against an authenticated revision. [CI run 52482993327](https://github.com/mkusaka/renovo/actions/runs/52482993327) passed the rootless OCI probe after the JSON preflight fix. This covers two disposable jobs with synthetic inputs.

## Verification record

- Local ohm-rust 1.100.0-18 with mold 2.37.1 passed formatting and all-target Clippy with warnings denied. CI independently uses upstream stable Cargo.
- An intermediate Nextest run passed 121 tests including manager contracts, CLI checks and 2,592 generated release permutations. Five environment-dependent tests are run separately.
- Python unittest passed 22 offline checks of comparison and inventory handling. These checks do not compare Renovo against a live Renovate run.
- [Debug benchmark](benchmark.md) produced identical output for all eleven runs. The result does not measure performance against Renovate.
- [Security evidence](security.md), [Kani harness](../verification/README.md) and [fuzz target](../fuzz/README.md) record outstanding verification. The presence of a harness is not a successful campaign.

The outstanding controls include a trusted production scheduler, resolver caches, supervised egress, independent registry provenance and verified remote publication. Keep production writes disabled while these gates remain open.
The initial fuzz smoke build timed out. A later instrumented local libFuzzer run completed 2,048 iterations with five synthetic seeds and no crash. It did not use AddressSanitizer. CI separately checks the locked fuzz workspace.

## Expanded verification

The 80-manager, 70-datasource frozen snapshot passed all-target Clippy,
145 default Nextest cases and 25 Python checks. Seven environment-specific
cases are separate. See the [identifier delta](provider-inventory.md),
[workspace boundary](workspaces.md) and [paired profile](group-benchmark.md).
The two pinned npm group captures include template interpolation and
explicit release inputs. Production registry, authorization and runtime
claims require independent evidence. The runner image and registry network
can affect these checks even when the offline cases pass.


## Continued verification

[CI run 52489505072](https://github.com/mkusaka/renovo/actions/runs/52489505072)
passed cancellation, timeout and offline lockfile probes. A later local
snapshot passed 179 default Nextest tests and 30 Python checks. The Docker
comparison includes suffix preservation. The current
[coverage table](provider-inventory.md) counts names and identifies
metadata-only formats separately. The [implementation log](implementation-log.md)
records which revisions each experiment covers.


## Operator evidence

[CI run 52495100887](https://github.com/mkusaka/renovo/actions/runs/52495100887)
passed the four grouping replays, scheduler and dispatch mutations,
resource gate, preview verification, authenticated TLS probe, cancellation
checks and offline artifact tests. The corresponding local optimized
planner measured 23,240 KiB peak child RSS and 117.756 ms median across
three repeated samples for 4,096 npm manifests. The benchmark excludes
the registry, controller and tool containers. The subsequent 230-test
snapshot passed all default Nextest cases with eight environment-specific
cases excluded. Production signing and live changes remain untested.

## Validation on 2026-12-29

[CI run 52498263331](https://github.com/mkusaka/renovo/actions/runs/52498263331)
passed the release rehearsal, five synthetic group replays, TLS checks and
the rootless worker tests for npm, Cargo and Bundler. The subsequent local
workspace transaction build passed 266 default tests with eight excluded
and 39 Python checks. Two members share one lock and a single local Git
commit. A competing lock or missing receipt prevents publication.

The [reference workflow](https://github.com/mkusaka/renovo/actions/runs/52496068117)
passed all four jobs including live public metadata and the pinned reference replay. The later local
two-permit check starts with the first permit held. Its result is scoped to
the documented bounds. See [verification](../verification/README.md) for
the proof assumptions and separate local fuzz campaigns.

[CI run 52498976145](https://github.com/mkusaka/renovo/actions/runs/52498976145)
passed the shared workspace branch transaction and SCM snapshot tests.
The next local snapshot passed 275 default tests including archive SRI
checks. Isolated channel tests subsequently verified child delivery and
pre-admission cancellation against a local TLS endpoint. These tests use
synthetic credentials and do not provision a production worker network.

## Native builds and self-hosting

The [read-only candidate jobs](https://github.com/mkusaka/renovo/actions/runs/52500775870)
passed on native Linux x86-64 and AArch64. Neither job signed nor uploaded
a candidate. [The regular pipeline](https://github.com/mkusaka/renovo/actions/runs/52500775877)
also passed. The [expanded checks](https://github.com/mkusaka/renovo/actions/runs/52498263528)
completed both sanitizer targets, both bounded proof harnesses, coverage
and the live reference comparison. The scheduled drift job was skipped on push.

Later local probes compared eight grouping cases, with no differences or
warnings. A pinned reference run matched all four npm and Cargo manifest
changes byte for byte. The verified npm publication rehearsal also passed
with the public archive and a disposable local repository.

## Additional checks on the public repository

The [concurrent worker probes](https://github.com/mkusaka/renovo/actions/runs/52501558468)
passed with two distinct running container IDs, isolated directories and
loopback-only interfaces. The corresponding [native builds](https://github.com/mkusaka/renovo/actions/runs/52501558530)
passed on both architectures. The next local aggregate passed 304 tests
with 11 environment-specific tests excluded. Both Cargo manifests matched
all 14 external dependencies with no spurious updates from their lockfiles.
The pinned range oracle matched four branches and ten proposed changes.
The read-only sample covers Renovo itself. It does not measure a multi-tenant
deployment or prove production behavior on private registries.

## Candidate verification checkpoint

[Native builds](https://github.com/mkusaka/renovo/actions/runs/52502565550)
and [regular CI](https://github.com/mkusaka/renovo/actions/runs/52502565752)
passed the two-project Cargo self-check. Subsequent local runs passed
331 Nextest tests and 51 Python tests. All three fuzz targets compiled.
The first twelve [wire vectors](protocol.md#compatibility-across-builds)
passed on seven local development binaries. Release readiness still
depends on testing the exact signed revision and deployment environment.

## Worker and recovery checkpoints

The [mixed batch CI run](https://github.com/mkusaka/renovo/actions/runs/52504699185)
passed its rootless resource probes and separate npm, Cargo and Bundler
workers. The subsequent local socket-pair build passed 351 Nextest tests
with 12 environment-specific cases excluded. Nine development binaries
passed 108 provider exchanges. The paired debug grouping run matched all
21 responses per worker with peaks of 7,624 KiB for the Rust example and
435,392 KiB for the Node reference. This sample excludes artifact workers.

The supervisor can now record launches and count surviving jobs. A record
means that launch was authorized. Only independent lock validation and
publication checks can establish the result of an interrupted batch.

## Paired reference and release review

The [native preview checks](https://github.com/mkusaka/renovo/actions/runs/52505542013)
passed on ARM64 and x86-64. Signing was skipped on this push.
[CI](https://github.com/mkusaka/renovo/actions/runs/52505541938) also
passed the packaged binary and runtime probes. The next local aggregate
passed 371 Nextest tests with 14 separate environment checks. A fresh
pinned capture matched all eight recommended preset groups and nine updates.
The opt-in grouping projection keeps 55 explicit grouping rules. It omits
two message rules and does not implement the entire recommended config.

Local Kani checked six release orders for three held permits with 781
checks and no failures, including 16 unreachable checks. The proof starts
from two valid reservations. The threaded checks separately exercise
cancellation during release. Review real deployments independently.

## Trusted supervisor validation

The [ledger run](https://github.com/mkusaka/renovo/actions/runs/52506471959)
and [reference suite](https://github.com/mkusaka/renovo/actions/runs/52504118611)
both passed. [Subsequent native previews](https://github.com/mkusaka/renovo/actions/runs/52507252881)
also passed on both architectures. A local intermediate Dockerfile editor
incorrectly accepted duplicate named stages. Requiring distinct stage names
restored the original rejection test without losing valid shared tags.

The corrected build passed all 391 default Nextest cases, with 15 separate
environment checks. Twelve development builds passed 144 protocol exchanges.
An isolated TLS exercise passed 13 supervised lookup cases including two
concurrent bearer scopes, expiry, unauthorized responses, redirect refusal,
a 64 KiB grant envelope and a 25,000-version response. This exercise used
synthetic credentials and isolated test trust. A successful lookup does
not certify a production registry or tenant boundary.

## Public planning candidate

[CI](https://github.com/mkusaka/renovo/actions/runs/52507252763) passed
the interrupted supervisor and two-slot mixed batch checks. The subsequent
local candidate passed 394 Nextest cases, 15 environment checks excluded,
and 68 Python tests. The 4,096-job debug replay peaked at 23,284 KiB.
The pinned grouping and manifest checks matched. Two additional collision
cases intentionally preserve distinct grouping identities.

On Unix, public planning now authorizes every dependency before handing
each read to fresh broker and reader processes. Seven local planning cases
validated the public-only route against synthetic loopback responses.
The opt-in test adapter substitutes the network destination. Live public
metadata is exercised separately in the reference workflow.

## Instrumented test and preview corrections

[CI](https://github.com/mkusaka/renovo/actions/runs/52509270654) passed
394 ordinary Rust cases, 12 runtime cases and 68 Python tests. The
[reference comparison](https://github.com/mkusaka/renovo/actions/runs/52509270599/job/162450595911)
passed three more live metadata tests and the pinned comparisons.
[Native preview builds](https://github.com/mkusaka/renovo/actions/runs/52509270655)
passed on both architectures. Those results did not include a signature.

The coverage run failed its read-only migration assertion under LLVM
instrumentation. Clearing the child's environment also discarded the profile
destination. The test now preserves only the runner's profiling destination
in addition to its tool path and still rejects any directory entry. Run
reference checks on source and test changes to catch such regressions earlier.
The preview verifier now checks both configured and resolved sysroot and
Cargo paths. See [release review](release.md#check-the-toolchain-path-separately).

## Coverage recovery and distribution evidence

The revised [instrumented migration tests](https://github.com/mkusaka/renovo/actions/runs/52510927502/job/162456551078)
passed with their original empty-directory assertion. The
[primary CI run](https://github.com/mkusaka/renovo/actions/runs/52510927632)
passed 394 ordinary cases, 12 runtime cases and 69 Python checks.
[Reference comparison](https://github.com/mkusaka/renovo/actions/runs/52510927502/job/162456551709)
passed the other three live Rust cases and all pinned comparisons.
The 4,096-job planning sample peaked at 31,568 KiB with a 33.3 ms median.
The [two native previews](https://github.com/mkusaka/renovo/actions/runs/52510927558)
reported GLIBC 2.39 as the highest numeric requirement on both machines.

Local remapping removed all observed build prefixes. Two independent
packaging passes over the same executable produced identical archive bytes.
The dependency inventory matched 93 registry packages and 178 dependency
edges. The generated members had no textual owner or group. An additional
negative test found that the verifier accepted those names if the checksum
was replaced. The verifier now requires both fields to be empty.

These are pre-release checks. No signed deployment artifact, production
tenant shadow run or live publication and rollback was established. The
coverage job checks nonempty output and does not enforce a percentage floor.

## Public corpus and process boundaries

A [read-only replay](public-replay.md) separates configuration compatibility
from synthetic updates on real manifests. The baseline uncovered missing
short Ruby requirements, omitted Go toolchains and incomplete test release
sets. Two real JSON5 policies still fail closed. npm dependency-type matching
now derives sections from the same manifest bytes used for extraction.

The mixed provider protocol rehearsal compared 15 local executable selections
including the controller and a packaged preview. Each returned two dependencies
and two native edits in one group. This is a fixture comparison, not an upgrade
guarantee. Candidate checks rerun it on the packaged executable.

Pinned reference checks now include 576 UTC schedule decisions and 91 Helm
releases. Linux CI also interrupts a live TLS handshake on lease revocation
and supervisor death. These checks complement the existing rootless offline
resolver tests. No candidate publication or signed release is implied.

## Public-data validation and compatibility limits

On the first public replay revision the [CI trial](https://github.com/mkusaka/renovo/actions/runs/52518972030)
passed 413 nextest cases and 91 Python tests. The [source coverage job](https://github.com/mkusaka/renovo/actions/runs/52519711924/job/162485757384)
reported 89.91 percent of lines, 90.45 percent of functions and 87.33
percent of regions. Initial local compilation ran out of memory while
instrumentation overlapped the test build. Retrying with one build job
succeeded. Keep source coverage and test builds separate on small hosts.

The [second public replay](public-replay.md) separates original policy
refusals, manifest-only changes, direct lock evidence, historical patches
and conditional local rollback. Two real Go commits matched byte for byte.
No live registry writes, dependency PRs, releases or repository script
execution were required. Pinned Ruby comparisons include 21 edits, 14
unchanged requirements and three explicit refusals of compound updates.

## Isolation and accounting

The npm, Bundler and Dockerfile metadata tests exercise all six directed
cross-manager denials. The registry receives no HTTP request for a rejected
scope. The worker receives no raw credential. The test uses synthetic
markers and loopback TLS. The offline image probe checks an actual concurrent
npm and Bundler pair separately. No installed package can obtain a grant
through this probe.

Two [additional scheduler proofs](../verification/README.md#symbolic-admission-and-refund-accounting)
cover arbitrary 64-bit reservations, including admission with no free
capacity. The verification workflow installs the pinned bundle once and
runs the harnesses sequentially to limit peak memory.

Signed candidates have a separate clean-checkout verification step after
the individual attestation checks. Tests cover a wrong revision, untracked
files, modified files and staged changes. Signature responses are simulated
in unit tests. Only a successful manual main run can supply the public
attestation evidence for this workflow.

## Policy and transaction checks

The two digest-bound public npm policy probes use only selected direct
declarations and synthetic next patches. Run `scripts/policy_oracle.py`
with the prepared reference checkout, `--binary` and `--public` pointing
to the staged corpus. The pinned reference grouped each pair and proposed
a separate lock maintenance branch in both cases. Effective npm ages were
606,600 seconds with a project rule overriding the preset and 261,000
seconds with the preset rule taking precedence over the global setting.
Both include a 30-minute buffer. Only the development pair had automerge
intent. The CI counterpart uses synthetic inputs. Neither probe executes
custom patterns, selects real releases, or grants publication rights.
These full configurations remain held in the native planner.

The [SCM canary](github-scm.md#main-push-canary) checks live reads on
trusted main pushes. Production writes remain a separate gate.

## Packaged behavior and memory trials

The matrix now checks 21 paired input and result hashes on both native
Linux runners. The same plan and SCM outputs were observed on both local
debug builds before and after changing the dry run to retain borrowed
paths and discard each completed replacement. A separate integration
test rejects noncontiguous files, stale later edits and duplicate keys.

The first large-manifest profile returned a 54,656 KiB peak on both builds.
The Python parent generated the fixture in memory before spawning the
planner. Its memory footprint contaminated the child measurements.
The corrected `scripts/manifest_memory.py BEFORE AFTER --runs 3` starts
a fresh measurement process, reads from a seekable file and alternates
binary order. Across 192 manifests and 12,601,541 input bytes, the same
output digest was obtained with peaks of 36,352 and 31,248 KiB, respectively.
This is a local debug workload. Timing varied under concurrent builds and
does not establish a release speedup.

The first live SCM canary stopped before network access because the event
used a 64-digit revision. The observer now compares the entire approved
object ID and rejects inconsistent widths. The write contracts are unchanged.

Offline plans now keep the slice parser below 1 MiB and use bounded
streaming above it. In a separate alternating run of the same large
debug fixture, peak child RSS fell from 31,384 to 24,416 KiB. The
median went from 12.57 to 14.20 seconds under concurrent compilation.
The result digest remained identical. The profile favors lower memory
at the cost of potential parser latency. Release timings remain open.

An instrumented subprocess that cleared its environment left its default
profile in the synthetic Git checkout and failed the clean-tree assertion.
The pnpm and external provider test drivers now pass through just the
coverage destination in addition to their explicit test variables.
The clean-tree assertion still includes untracked files.

The [read-only main observation](https://github.com/mkusaka/renovo/actions/runs/52528625956/job/162518612770)
passed after the revision width change. It fetched the real repository,
branch and open PR list twice and held the incomplete plan. The check
does not exercise a populated bot ledger, remote writes or rollback.

## Scoped access and release checks

The credential broker can resolve a handle only after validating the job
and the entire binding list. The lazy-path TLS test exercises npm, Bundler
and Dockerfile channels separately. The [isolated probe](../scripts/paired_oci.sh)
uses synthetic headers, a fixed transport adapter and the production CLI.
It checks broker and worker delivery independently from real TLS.

The [retry transition proof](../verification/retry-notes.md) checks the
three steps separately. Their composition is reviewed manually. The
bounded whole-sequence proof and cancellation check remain independent.
The native package matrix now rebuilds in a second target directory.
Real signature verification and promotion are still pending.

## Native preview and timezone evidence

The [native matrix](https://github.com/mkusaka/renovo/actions/runs/52530782084)
at `54d380b` passed both 462-test suites with 17 environmental exclusions,
the same 21 behavior hashes and both planning budgets. See the
[measured RSS and latency](benchmark.md#packaged-linux-planning).
The push did not invoke attestation or promotion.

The next local build passed 476 cases with 19 environment-specific exclusions,
143 Python tests and Clippy. The regional scheduling comparison matched
5,250 decisions over 175 zone and instant combinations in 16 regions.
This sample includes gaps and folds. It does not establish that all future
time zone data releases agree. The pinned release-age migration comparison
matched 69 decisions over eight profiles with no change to unflagged plans.

## Workload boundaries and publication

The [main CI run](https://github.com/mkusaka/renovo/actions/runs/52530782046)
verified the GitHub snapshot and held the incomplete group. Its credential
was read-only. The next local integration run passed 491 Nextest cases,
with 20 environment exclusions. The additional schedule probe agreed on
5,100 decisions across 51 schedules. The pinned npm peer probe matched
20 cases and 13 replays. For 13 npm range cases, both auto and replace
matched manifest results. Two auto decisions requested a lock-only update
upstream, which still needs a separate resolver.

The public Yarn Classic graph had 14 direct dependencies, 239 selectors,
206 records and 272 edges. The synthetic Yarn branch comparison agreed
on membership and manifest contents in three cases. Two singleton branches
retained a group name that the reference omitted. A lock-only update did
not satisfy the previous exact selector in four upstream probes. The
independent lock receipts test byte preservation and integrity separately
from the pinned upstream reader.

## Provider and policy comparison

At `20fca13`, local Clippy passed with warnings denied and Nextest passed
511 cases with 20 skipped. The [CI test job](https://github.com/mkusaka/renovo/actions/runs/52535514056/job/162539660681)
also exercised rootless and separate offline image checks. The migration
test matched 13 additional npm manifest selections after making the default
strategy explicit. Two hash-bound public configurations participated in
160 maintenance window decisions and 16 target checks, all matching the
pinned reference. These decisions do not generate missing lockfiles.

The monorepo catalog probe matched 734 assignments. The first comparison
found two differences for a duplicate selector. Preserving the last value
at the existing key position corrected both. Pulumi and Drupal controls
matched 15 updates across nine groups, with two additional digest checks.
The group-only probe for recommended and best-practices matched 34 labels
per profile. It reports omitted policy, including 242 and 255 rules
respectively. Never treat those projections as approval to run the full
presets.

## Release checks and remaining deployment evidence

- [All reference jobs for 20fca13](https://github.com/mkusaka/renovo/actions/runs/52535514112)
  passed. The scheduled upstream check was excluded for the push.
- A local test of revision `99d1df3` passed 547 cases and failed on the
  migration harness writing to a closed pipe. [The CI run](https://github.com/mkusaka/renovo/actions/runs/52539071956)
  reproduced the failure even though both packaged builds passed. The
  test now prepares input before spawning. All seven migration tests
  passed against the same binary, followed by 40 consecutive repetitions
  of the affected case. Invalid options must still fail with no stdout.
- Private artifact dispatch binds the exact request including runtime image
  IDs and limits to an independently reviewed digest. Credential resolution
  happens after admission. The Linux replay directory needs durable shared
  storage and the operator must authenticate the controller and image pins.
- The recursive pattern and nested JSON projection comparison matched 34
  dependency rows in 25 cases. The rule matcher agreed on 90 selections.
  These are bounded comparisons. Arbitrary JSONata, arbitrary helper
  expressions and the complete policy bundles remain outside these probes.
- Two archived GitHub PRs were held against an unrelated ledger. That
  result exercises conservative matching only. It does not validate
  authenticated reviewer collection or authorize a write.
- The deployment switch and reversal were exercised with local builds.
  A real signed pair, an approved deployment target, observed production
  shadow results and a real rollback are still missing.

### Worker limits and public graph replay

- [Main CI on 93f0cf9](https://github.com/mkusaka/renovo/actions/runs/52540786328)
  passed, including the previously failing migration path. The three
  isolated worker peaks were 10,981,376, 21,487,616 and 36,962,304 bytes
  under 512 MiB limits. Admission reserved at most 1,024 MiB for two
  active workers and returned all reservations. Peak readings are
  per worker and cannot establish total simultaneous host memory.
- [Native preview builds](https://github.com/mkusaka/renovo/actions/runs/52540786466)
  passed on both Linux architectures. Push runs do not sign artifacts.
  The public shadow comparison also passed in the [prior reference run](https://github.com/mkusaka/renovo/actions/runs/52539072010).
- A transient socket deadline exposed an OS-dependent error class.
  Normalizing exhausted reads and writes to the protocol timeout passed
  ten consecutive focused runs. Deadline enforcement remains enabled.
- The pinned Gradle comparison checked two catalog edits against eight
  artifact payloads with no wrapper execution. Extended calendar probes
  matched all 8,127 decisions. A local replay of nine public projects
  preserved every report digest after changing JSON validation.
- The npm checks now include an npm 9 graph, synthetic npm 11 updates,
  and four hash-bound public snapshots. Two stale root identities remain
  held. The two aligned projects cover 1,043 package records with 107
  nested entries and 2,251 resolved edges. Reading those graphs does not
  authorize changing transitive versions.
- Fifteen direct range floor changes in the two aligned projects matched
  offline npm 11.21.3 lock output byte for byte, with no installed record
  changes. Replanning yielded no further groups. The two opt-in preset
  slug collisions also matched the reference across twelve variants and
  108 projected updates. Generic conflicting slugs remain unsupported.
- Local Nextest passed 588 tests at 2185bfe with 23 environment-specific
  tests skipped. The Linux activation rehearsal uses simulated provenance
  and container responses. It verifies switching and restoration logic only.
### Private channel fixture isolation

Both the [main job](https://github.com/mkusaka/renovo/actions/runs/52543804257/job/162568144781)
and [ARM build](https://github.com/mkusaka/renovo/actions/runs/52543804394/job/162568144905)
observed connection reset before the one-second lease elapsed. Passing
one additional inherited file descriptor reproduced the exact reset
locally. The positive test launcher now closes unrelated runner descriptors
before replacing itself with the CLI. The production preflight and the
negative tests with deliberately inherited descriptors are unchanged.
All eight channel tests passed ten consecutive times with an extra
descriptor on the test harness. No deadline or assertion was relaxed.

### Shadow and label controls

- Staging can require a digest covering the private shadow inputs and
  budgets, followed by replay against the exact staged executable.
  Seven activation rehearsal stages passed. Three rejected switches
  preserved the active build. The run used 185 real plan invocations
  with simulated Git, provenance and worker observations.
- The opt-in singleton presentation comparison now checks six labels
  each for Yarn and Bun, plus all twelve projected group variants.
  The executable identity and the display label remain separate.
- Offline branch creation, stale approval denial, retries, withdrawal
  and restoration passed on the two npm projects in both Git object
  formats. No remote refs changed in these rehearsals.

### Locked catalog comparison

The opt-in bump strategy now distinguishes a sibling npm lock snapshot
from a manifest with preselected target releases. The lock filename is
a context signal only. It does not authenticate an artifact. For stable
caret and tilde requirements the minimum satisfying published version
is the comparison base. No satisfying release skips the declaration.
An empty catalog holds affected groups with a warning. Exact pins are
outside this projection. Eighteen pinned lookup cases matched on eight
edits and two empty-catalog warnings. Both catalog shapes matched the
four public npm samples in both modes, including output bytes.

The first all-target build of the projected group change found a test
fixture missing the new resolver flag. Initializing it to the ordinary
non-projected state preserves the reference digest check.

### Direct peer and reproducible field controls

- A disposable Node peer running the pinned Renovate npm extractor
  and editor matched the Rust supervisor on five dependencies and four
  intermediate edits in two groups. The stale edit control was denied.
  This is a synthetic protocol comparison with no registry credentials.
- The [offline public replay](public-replay.md) passed all 22 stages
  with a single staged build. The sample included 91 extracted pins,
  80 patch controls, eleven historical updates, 160 local branch trials
  and both npm catalog shapes. Replays are read-only toward upstream
  repositories. They do not constitute a production rollout.
- The cancellation and refund harness passed 3,370 concrete cases and
  a bounded Kani run with 881 checks, zero failures and 17 unreachable
  properties. The ordering is fixed. This is not a general concurrency proof.
- The CI queue accumulated superseded commits, including revisions with
  known failures. New pushes can replace earlier push checks on the same
  ref. Manual dispatch and scheduled reference checks have independent
  concurrency identities. Only the exact reviewed revision can pass
  the pre-signing check.

### Reproducible inputs and packaged measurements

- Staging by immutable revision fetched 60 files totaling 1,203,083
  bytes. All 60 SHA-256 digests matched the reviewed inventories.
  The eleven history entries use verified first parents.
- Local Nextest at 4e16bf0 passed 617 cases and skipped 23 external
  controls. The [x86-64 candidate](https://github.com/mkusaka/renovo/actions/runs/52546679276/job/162578104933)
  passed the same tests and produced identical offline rebuild bytes.
  The 192-manifest plan peaked at 22,120 KiB with a 167.33 ms median.
  The two request decoding controls peaked at 22,136 KiB and took
  41.72 and 42.23 ms on that runner. The rebuilt copy is a repeat of
  the same code, not a prior release.

### Linux isolation gate

The [4e16bf0 CI run](https://github.com/mkusaka/renovo/actions/runs/52546679281)
and [both native architectures](https://github.com/mkusaka/renovo/actions/runs/52546679276)
passed. All three rootless workers reproduced the same locks at 128 MiB
per job as at 512 MiB. The tight run recorded a maximum single worker
peak of 36,724,736 bytes, a reservation peak of 256 MiB, one queue stall
and zero outstanding reservations at exit. The authenticated registry
fixture followed by offline workers also passed. This small fixture
cannot predict the required cap for arbitrary projects.

At 73753fe local nextest passed 621 tests with 23 environment-specific
skips. The fresh 60-file corpus passed 22 of 22 stages. The old and new
clients agreed on 125 edits and 88 registry responses per direction.
Explicit npm bump controls now supply a validated lock graph and match
all 13 cases. The omitted strategy remains a known difference.

### Public policy and custom manager checks

At bae1ea9, [CI](https://github.com/mkusaka/renovo/actions/runs/52550519165),
[native package checks](https://github.com/mkusaka/renovo/actions/runs/52550519017)
and [reference checks](https://github.com/mkusaka/renovo/actions/runs/52550519162)
passed. The tight worker run peaked at 36,958,208 bytes for a single job.
The reference run recorded 90.20% line coverage and completed 14 bounded
proof harnesses. Neither architecture produced a signed candidate.

Two pinned public policies exercise operational overrides without executing
them. The native assessment keeps publication blocked. A separate reference
probe resolves 793 and 796 rules upstream. The regex comparison found a
real difference for repeated references on separate lines. The editor
now accepts the unambiguous direct-capture case. Six synthetic edits using
the public rule matched Renovate byte for byte. The original workflow
has no matching annotation and serves as a negative control.

### Shadow inputs from public npm histories

The two original best-practices configurations matched 40 upstream
age observations and 40 group and merge flag observations. Eight of
twenty probes for eslint-plugin-with-tsc-error and ten of twenty for
pi-speed-mode had groups. The merge settings differed for all twenty
probes between projects. No flag is used as publication approval.
The regex controls reject all 12 inputs carrying unsupported metadata
at extraction, planning and patch time, including mixed inputs.

The new export obtains declarations from the pinned Renovate npm manager
without running Renovo to compute expected answers. Four public histories
produce 16 pairs. All passed the activation comparison with independent
65,536 KiB and 2,000 ms budgets. These projections exercise the
activation code. They leave the live deployment and signing gates open.

### Publication and release rehearsals

On bdb743d the public shadow export added 16 policy pairs to the nine
synthetic controls in a local activation rehearsal. All seven scenarios
passed using the preceding CLI revisions. The public histories supply
manifest and lock bytes, while release catalogs are restricted to the
installed and declared versions.

The process-level publication rehearsal covers both Git object formats.
A prior build accepted a mismatched ref response in the negative control.
The updated publisher checks the full ref, type and object ID after each
operation. The two lost responses were reconciled with four total POSTs
per format. The simulated publisher never contacted GitHub. Release
client tests now exercise two archive verification subprocesses and
reject errors on either architecture. These tests use no signing service.

[CI on bdb743d](https://github.com/mkusaka/renovo/actions/runs/52556250334)
passed 637 nextest cases, with 23 skipped in the default run.
The two-platform [preview](https://github.com/mkusaka/renovo/actions/runs/52556250322)
also passed. The 128 MiB worker trial recorded 36,855,808 bytes for the
largest worker and no residual reservation.

A literal empty group name exposed four mismatches in five ordinary
planning controls. Treating the empty value as an explicit reset in the
shared merge path matched pinned grouping while preserving whitespace
and templates. Fourteen inspection profiles agreed on 280 age and 280
group and merge observations. The separate private CLI rehearsal matched
two synthetic lookup grants and worker inputs, plus denial before both
lookup and dispatch on a changed batch and a consumed approval.

The local bdb743d build passed Clippy and 637 nextest cases with 23
skipped. Publication rehearsals used both object formats and simulated
transports. The [hosted switch trial](release.md#hosted-worker-switch-trial)
keeps the worker check separate from signing and uses the reviewed
preview and a second build in a disposable installation.

The [bdb743d reference run](https://github.com/mkusaka/renovo/actions/runs/52556250328)
fetched all 60 pinned inputs, matched all 16 shadow pairs and passed
24 of 24 public stages. The release review, signing and attestation
verification jobs remain manual. No production environment was modified.

[Hosted CI on 3b7bad5](https://github.com/mkusaka/renovo/actions/runs/52559093488/job/162621242386)
passed the three authenticated worker tests, including rejection of partial
output. Real rootless profiles passed all five switch outcomes with nine
shadow cases. Both [native builds](https://github.com/mkusaka/renovo/actions/runs/52559093478)
passed offline rebuild comparison. The [reference job](https://github.com/mkusaka/renovo/actions/runs/52559093505/job/162621242533)
failed during synthetic CLI startup. The next revision selects a private
networkless Podman root filesystem on CI and distinguishes runtime from
fixture failures. It also adds a [literal policy budget](benchmark.md#many-literal-selectors).

The [6a65e16 reference job](https://github.com/mkusaka/renovo/actions/runs/52562074556)
passed the networkless Podman rehearsal and all 24 public stages. At
4,096 rules the hosted planning trial recorded 28,272 KiB peak RSS.
[Worker tests](https://github.com/mkusaka/renovo/actions/runs/52562074413)
observed 36,900,864 bytes peak cgroup usage with a two-slot limit and
no outstanding reservations at exit. Both [preview architectures](https://github.com/mkusaka/renovo/actions/runs/52562074511)
passed offline rebuild comparison. Signing and production activation remain open.

### Provider and deployment checks after 6a65e16

- Two supervised upstream peers matched four npm edits and two Cargo
  edits. The Cargo editor needs one disposable file to validate its
  replacement. Only its dedicated peer can write that file.
- Public replay at e6f0625 passed all 24 stages locally. A disposable
  installation switched in both directions between 6a65e16 and e6f0625
  while a planner was reading from a pipe. Old and fresh plans matched.
- The next local comparison passed 47 npm peer cases under two policies,
  30 repeat plans and 34 proposed edits. All 18 projected group variants
  matched for 162 updates. Docker matched 586 of 597 cases. The remaining
  11 cover bounds, tie policy and strict calendar validation.
- The signing gate's job filter accepted job records retrieved for
  6a65e16. This tested recorded job identities separately from the live
  branch check. Neither a signature nor a deployment was requested.

On e6f0625, local Ohm Nextest passed 655 tests with 25 excluded.
[Hosted CI](https://github.com/mkusaka/renovo/actions/runs/52569064274),
[reference, fuzz, coverage and bounded proofs](https://github.com/mkusaka/renovo/actions/runs/52569064302)
and [both Linux previews](https://github.com/mkusaka/renovo/actions/runs/52569064365)
passed. No attestation job ran. Subsequent local changes expanded the
three-reservation proof to arbitrary fitting u64 requests. The
[proof record](../verification/README.md) lists assumptions and results.

The [f189e5c coverage run](https://github.com/mkusaka/renovo/actions/runs/52571205962/job/162663481744)
reported a transport error in the unsupported-schema fixture before the
client could validate the peer's reply. The runner did not record an OS
error code. The interop tests now serialize fixture installation and
execution within each test process to avoid concurrent executable writes
and forks, and report the fixture mode and error kind on a launch failure.
The schema and timeout assertions remain unchanged. This test-only lock
does not affect separate Nextest processes or production scheduling.

[CI on 100fd7d](https://github.com/mkusaka/renovo/actions/runs/52572515598/job/162668039288)
passed 688 Nextest cases with 25 skipped by that invocation. The separate
hosted worker rehearsal confirmed three profiles, nine shadow pairs and
two in-flight readers across upgrade and rollback. The [dense planning
sample](benchmark.md) now has optimized hosted measurements. The local
all-target Clippy pass on f189e5c succeeded. Its concurrent Nextest build
was killed before running the suite, so it supplies no local test count.

The [reference run](https://github.com/mkusaka/renovo/actions/runs/52572515618)
on 100fd7d passed public comparison, coverage, fuzzing and all 14 Kani
harnesses. The [unsigned candidate](https://github.com/mkusaka/renovo/actions/runs/52572515578)
passed offline rebuild checks on both Linux architectures. These runs
supply no signed release evidence.

### Policy, isolation and release verification

[CI on 3792464](https://github.com/mkusaka/renovo/actions/runs/52575239821/job/162677592764)
passed 703 Nextest cases with 25 skipped by that invocation. Separate TLS
tests covered early metadata rejection before dispatch. Hosted workers
completed nine shadow cases across three profiles, with two live readers
during upgrade and rollback. The dense one-job 4,096-update benchmark
reported a 22.758 ms median and 33,208 KiB peak RSS. This measurement
does not include 4,096 simultaneous package rules.

A combined local build with parsed policy reuse and composite action
support passed 24 of 24 public replay stages, including both Git object
formats and the performance gate. The next Yarn Classic preview matched
11 development manifest changes and 239 selector resolutions against
the pinned upstream reader. The range inspection matched 32 synthetic
decisions and independently observed 24 real declarations. No repository
updates were published by those comparisons.

The [unsigned candidate run](https://github.com/mkusaka/renovo/actions/runs/52575239682)
on 3792464 passed both Linux architectures. The signed promotion jobs
were skipped. See [release verification](release.md) for the local memory
comparison and its simulated authentication boundary.

[Reference on 3792464](https://github.com/mkusaka/renovo/actions/runs/52575239954)
passed bounded fuzzing, coverage, upstream comparison and verification.
The hosted mixed batch recorded largest single-worker peaks of 37,109,760
bytes at 512 MiB per worker and 36,675,584 bytes at 128 MiB per worker.
Both allowed two simultaneous reservations. These are individual cgroup
measurements for the fixture, not total memory use across all processes.

The local replay on a2fcd31 passed all 25 stages. After adding the pnpm
pin comparison the next local build passed 26 stages, including both Git
object formats. The verified mixed pnpm preview additionally reproduced
seven development pins under a synthetic rule and left all five runtime
ranges unchanged. These local exercises do not publish any changes to
the sampled projects.

[CI on a2fcd31](https://github.com/mkusaka/renovo/actions/runs/52578558750/job/162689122723)
passed 726 Nextest tests with 25 skipped by that invocation. Separate
hosted jobs covered the worker switch and rollback. The 4,096-rule
grouping gate produced 4,096 updates in two groups at 27.31 ms median
and 33,372 KiB peak child RSS. Both [candidate rebuilds](https://github.com/mkusaka/renovo/actions/runs/52578558714)
passed without signing. The later local 26-stage replay also passed
with the intervening Git writer controls in both object formats.

[Reference on a2fcd31](https://github.com/mkusaka/renovo/actions/runs/52578558725)
passed comparison, Kani, coverage and bounded fuzzing. The subsequent
local schedule replay matched 13,230 decisions across 98 expressions
and 135 UTC times. A fresh-home Cargo metadata check passed on the
synthetic inherited workspace. Reference CI now resolves the toolchain
before clearing the environment so the scratch home needs no rustup
configuration. The workflow path filters cover changes to activation,
the release checks and the fuzz harness. Pinact and actionlint passed.

On 6e926db the first local 26-stage replay returned status 1 on the
best-practices comparison only. Both a direct repeat and the isolated
driver with the same binary passed. The original cause is unknown.
The driver now distinguishes a child timeout and signal termination
from ordinary comparison errors and still fails on any of them.
The subsequent local replay passed that stage. The updated Python suite
passed 245 tests. Two concurrent Clippy code-generation attempts were
killed. A local Ohm build with one frontend job, one backend job and
128 codegen units completed, with a separate Clippy metadata check.
See the [lock callback](../fuzz/README.md) for the 19-seed campaign.

### Local withdrawal and compatibility checks

The full follow-up replay with the new diagnostic driver completed all
26 stages, including both Git object formats. A separate regression
failed against the previous binary when retrying a withdrawn tree.
Both local create and reuse transactions now require the matching
recovery ref to be absent. Eight local Git tests and the competing
writer test passed with the change. The disposable Git tests do not
establish remote write safety. The scoped preset comparisons also
passed for 22 npm catalogs and 12 action digest cases.

### Additional policy and recovery evidence

Policy-bound previews reproduced 11 Yarn pins and three pnpm pins on
two public configurations plus seven pnpm pins under a synthetic policy.
Running the previews again proposed zero additional pins. The independent
Ruby check agreed on 21 direct declarations, 89 specifications and 122
resolved edges. Neither check grants publication authority.

The local withdrawal trial passed on all nine SHA-1 snapshots. One SHA-256
trial failed for modi during concurrent compilation. Its isolated rerun
completed 19 groups. The cause was not recorded. The driver now labels
timeouts separately and requires the expected rejection on retries.

At `6e926db`, [CI](https://github.com/mkusaka/renovo/actions/runs/52583892296)
passed with 773 Nextest successes and 25 skips in the main suite.
[Reference checks](https://github.com/mkusaka/renovo/actions/runs/52583892318)
and [both native preview builds](https://github.com/mkusaka/renovo/actions/runs/52583892173)
passed. No signing job ran. The next local candidate passed the npm, Cargo
and Go peer audits together on a repeat after an earlier undiagnosed
failure. The Cargo exchange took 54 seconds under load, close to the
60-second session deadline. The separate private namespace rehearsal
observed two workers, one approval and two denials after the framing change.

### Read-time grants and bounded batches

The ARM64 test at 4936ffb failed on the old assumption that mixing
Docker and npm always rejects a peer preset. The replacement compares
all groups and warnings to explicit npm and Bun rules and checks the
Docker target. All five focused peer tests passed. At 756a964 a local
library run passed 211 tests with nine ignored, and the scoped TLS case
passed separately. In that case, each of npm, Bundler and Docker has a
cancelled request and a successful request in separate child processes.
The synthetic registry checks a different authorization value for each.

The preallocated FIFO passed both decomposed proofs. The combined proof
at 1,500,000 KiB ran out of solver memory in propositional reduction.
The terminal failure takes precedence over partial check counts. The
[separate trial](https://github.com/mkusaka/renovo/actions/runs/52590960272)
uses an explicit upper bound on the verifier. See the [proof notes](../verification/README.md).

### Recovery, lock graphs and proof evidence

At 756a964 the hosted ARM64 candidate passed 831 Nextest cases, with
25 skipped. A later local Ohm and mold integration pass ran all 125 test
files at 04685d2 separately. All compiled with Clippy warnings denied,
631 tests passed and 16 were ignored. A subsequent npm comparison
matched 23 pins and held two incomplete graphs. The mixed npm, Bundler
and Cargo synthetic test kept all six files atomic through withdrawal,
restoration and retry with both Git object formats.

A simulated local switch between two builds passed initial activation,
three denial cases, upgrade, rollback and idempotence with 25 shadow
pairs. Independent process-exit tests now exercise both real link and
rename boundaries. The rehearsal supplies test archives and an
authentication double and cannot serve as actual signature evidence.

The preallocated combined proof reached 929 checks with no failures at
unwind two and both loop-unwinding assertions passed. See the proof
record for exact inputs and scope. The reference workflow now runs this
case in addition to the previous scheduler and stream checks.

### Batched Git reads and output accounting

A synthetic repository with 256 distinct small text files produced
byte-identical snapshots before and after batching. With one warm-up
per executable and three alternating timed trials on a shared host,
median elapsed time fell from 3.532 s to 0.376 s. Both local builds
used Ohm and mold without release optimization. The result measures
process overhead on a small fixture. Git tests cover both object
formats, repeated and empty blobs, literal paths and chunk boundaries.

The hosted preallocated dispatcher passed all three harnesses in
[run 52590960272](https://github.com/mkusaka/renovo/actions/runs/52590960272).
The main test job at 756a964 stopped on a stale mutation anchor after
stream allocation changed. The campaign now includes reservation and
finalization and targets saturating subtraction. The baseline passed
and all 14 output mutations were detected locally.

### Worker input and staging

At 3d9f8c9 the hosted mutation campaigns, paired OCI and both native
preview builds passed. The artifact step failed three tests involving
npm. The restricted report omits worker diagnostics. The same offline
fixture passed with npm 11.21.3 outside Podman, so the cause is still
unconfirmed. The bridge now reads the payload to EOF once, then splits
the private file. A local dash replay passed 12 pairs including two
8 MiB inputs. The local integration suite at that commit passed 649
cases across 129 files with 16 ignored. A later local build passed 219
library tests plus six separate TLS checks.

For 256 existing files, stage-check used one bounded raw diff, chunked
tree lookups and a shared blob reader. Three alternating timed trials
after warm-up returned identical receipts. The elapsed medians for
SHA-1 were 10.71 s before and 0.24 s after, and for SHA-256 10.72 s
and 0.16 s. The host was shared, builds were unoptimized and the
benchmark excludes network and publication. A 257th file, NUL data
and a mode change each blocked approval.

### Hosted worker recovery, scoped approvals and promotion

[Hosted CI at 78c5bdc](https://github.com/mkusaka/renovo/actions/runs/52596725755)
passed after the single-drain bridge change. All six artifact cases and
three pinned registry and worker tests passed, including late failure.
Both native builds and the comparison, coverage, fuzz and verification
jobs succeeded. The successful rerun does not isolate the cause of the
earlier npm failure.

The offline inspection rehearsal exercises a stale credential binding,
denial after repair with a spent approval, and recovery using a newly
issued approval. A separate switch between two development binaries
and back denied all three replays. The tests use a disposable root and
synthetic data. They provide no evidence about production credentials.

Eight activation scenarios with 25 shadow pairs passed locally on
development builds, including a moved main ref after the final shadow
comparison. The rehearsal simulates the runtime, GitHub observations
and attestation responses. Real attestations and operator-approved
rollout evidence remain outstanding. A successful push alone does
not authorize promotion.

### Manager policy, worker admission and replay evidence

The [CI run at 4c28f8f](https://github.com/mkusaka/renovo/actions/runs/52691154598),
[reference checks](https://github.com/mkusaka/renovo/actions/runs/52691154647)
and [preview builds](https://github.com/mkusaka/renovo/actions/runs/52691154615)
passed. The regular Nextest selection passed 879 tests and skipped 25.
The preview artifacts cover x86-64 and ARM64. Signing and production
activation were not part of these runs.

Subsequent changes extend manager-scoped path and dependency policy to
117 manager names and compare 468 scoped decisions and 1,710 file decisions
against the pinned implementation. This checks selection, not full parser
or lockfile parity. Missing path configuration now excludes dependency
directories while explicit empty lists remain meaningful.

Worker admission checks credential variable presence, tmpfs flags and
capacity, and cgroup controls before accepting input. A separate synthetic
TLS case assigns distinct npm and Bun credentials on one registry host.
The Git scale gate checks both object formats against real CLI output.
Promotion rechecks the reviewed corpus after the last audit, in addition
to checking each pair before execution. It still relies on trusted
read-only storage and an independently supplied digest.

### Scope and registry verification at 42039253

[Main CI](https://github.com/mkusaka/renovo/actions/runs/52693647869)
passed 891 regular Nextest cases and skipped 26. The independent TLS
selection passed seven cases including the distinct npm and Bun grant
test. Four rootless sandbox cases, the paired offline container, all
six artifact cases and the three registry-to-worker cases passed.
Both [preview builds](https://github.com/mkusaka/renovo/actions/runs/52693647787)
passed. See [memory measurements](benchmark.md).

The [reference run](https://github.com/mkusaka/renovo/actions/runs/52693647781)
passed verification and coverage but failed in the Node matcher subprocess.
The next push superseded fuzzing. The failed probe did not expose stderr,
so the original cause is unconfirmed. A separate Node 24 reproduction
found that synchronous stdin reads can return EAGAIN after initialization
of a nonblocking pipe. Both matcher and release bucket probes now consume
JSON asynchronously. The regression uses the actual input statements
with a payload above one MiB and no repository imports. This checks
transport separately from agreement with the pinned implementation.

### Pinned comparison at e8813d9e

The [hosted comparison](https://github.com/mkusaka/renovo/actions/runs/52694731792/job/163079804366)
passed after switching the two Node probes to asynchronous stdin reads.
It matched 468 manager decisions, 1,710 file filters, 1,008 package rule
decisions and five labels against Renovate at
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`. Group replay checked 15
updates across 12 groups and 25 release bucket scenarios, with zero
differences. When all effective policies disable major separation,
candidate selection now retains one eligible winner before applying its
rendered name and slug. These results cover the selected cases only.

Follow-up tests cover manifest receipts, GitHub object ID width in offline
replay, locked worker scratch mounts and structural Bundler output checks.
An invalid input directory used in place of an archive previously leaked
one descriptor per request in a development build. Thirty attempts left
zero additional descriptors after the fix. Candidate checks report only
digests and architecture after validating archive contents. These checks
do not grant release approval or establish a production rollout.

[Main CI](https://github.com/mkusaka/renovo/actions/runs/52694731754),
[reference checks](https://github.com/mkusaka/renovo/actions/runs/52694731792)
and [both previews](https://github.com/mkusaka/renovo/actions/runs/52694731753)
completed successfully at e8813d9e. Nextest passed 899 tests and skipped
27 in its ordinary selection. CI separately passed seven TLS cases,
four rootless cases and seven artifact cases including the Bundler
environment probe and retry. The largest individual worker peak across
the three test budgets was 37,015,552 bytes. This is a cgroup reading
for one worker, not the aggregate peak. The manifest, registry and lock
fuzz campaigns completed 527,332, 1,290,041 and 387,265 runs respectively.
The offline release checker accepted the required job identities and
revision from GitHub. No production deployment or signing was performed.

### Promotion checks and dependency scope

At 5a0a298f the [CI run](https://github.com/mkusaka/renovo/actions/runs/52696756157)
passed 902 ordinary nextest cases with 27 skipped, 293 Python tests and
41 targeted mutations. The [reference jobs](https://github.com/mkusaka/renovo/actions/runs/52696756168)
reported 90.46% line coverage, 15 Kani harnesses and 2,283,543 fuzz runs.
There were 11 known Docker differences. The [two architecture previews](https://github.com/mkusaka/renovo/actions/runs/52696756188)
passed on push. Signing and verification of signed archives remain open.

The next validation batch covers Docker candidate order and external
image references, conditional grouping templates, a pip reference peer,
and job-specific npm, Bundler and Cargo lock checks. A private job must
resolve its authorized version even when another version satisfies the
manifest range. The GitHub write path requires repository and owner IDs.
Release checks now compare the latest workflow attempts before and after
reading job results. Promotion receipts bind the archive, policy, shadow
input and performance limits. A synthetic receipt or a branch test alone
cannot establish a production promotion.

### Scoped worker validation on the verification branch

[Linux verification at 4c476d0b](https://github.com/mkusaka/renovo/actions/runs/52704792704)
passed Clippy, 943 nextest cases (30 skipped), 299 Python tests, and all
44 targeted mutations. The separate provisioned jobs passed seven broker
TLS cases, four rootless cases, nine artifact cases and four private
broker-to-worker cases. These include overlapping Bundler and npm
cancellation, both launch records disappearing, and denial of an npm
resolution compatible with the manifest but absent from the exact grant.
The largest individual worker peak across the three admission budgets was
37,462,016 bytes. The credential scope tests use synthetic grants.

The next verification batch includes the v2 private control, custom
Docker versioning, bounded JSONata field selection, a grouped 1,024-pin
worker and calendar schedule controls. These require their own evidence.
The release decision remains open pending full acceptance, independently
verified signed artifacts and production rollout evidence.

### Main push and grouped memory measurement

[Main CI at 4c476d0b](https://github.com/mkusaka/renovo/actions/runs/52705870951)
passed the live read-only SCM check, upgrade and rollback with two open
readers and nine shadow cases. The [reference run](https://github.com/mkusaka/renovo/actions/runs/52705870942)
passed all 15 bounded Kani targets. Coverage stopped in the subprocess
timeout fixture before it could report metrics. Its replacement requires
a fresh hosted measurement.

[Branch verification at 26fe43d5](https://github.com/mkusaka/renovo/actions/runs/52705893608)
passed 953 nextest cases with 31 skipped, 303 Python tests and ten
provisioned artifact cases. The single grouped npm worker generated
96,465 lock bytes for 1,024 direct edits with a measured peak of
45,064,192 bytes under a 268,435,456-byte cgroup limit. This controlled
offline case does not estimate general npm graph memory or fleet RSS.

### Upstream review on 2026-12-30

The [19 commits after the reviewed pin](https://github.com/renovatebot/renovate/compare/f9ee0f07010bbb1d12c10a3119d24c4d916ff114...d20d23f28f297b4ff3308e6bb60e7effc05e2a58)
changed no module names. The two untruncated Git trees yielded the same
283 inventory keys including the four shared roots. The earlier inventory
reproduced the checked-in report. Across the two lib trees, two test
TypeScript paths were added and two changed. Two other TypeScript files
were added and ten changed. Directory and file counts overlap.

| Changed area | Review result |
| --- | --- |
| NuGet | Lock path discovery changed, including inherited project settings. Review manifest publication when a companion lock could be stale. |
| Helm, Python version, Terraform provider | Upstream changed public cache classification. Keep Renovo grants scoped to the approved origin and package. A cache hint cannot authorize a network call. |
| Bitbucket, Bitbucket Server, Gerrit, GitLab | The four PR cache changes add type annotations and formatting. No new live write behavior is implied. |
| Shared configuration | The default upstream worker image changed. Renovo continues to require separately reviewed image digests. |

The reviewed reference stays at f9ee0f07. The new inventory checks reject
duplicate paths, invalid object IDs and ambiguous module names. Counts of
changed TypeScript files are diagnostic and do not establish runtime parity.

### Hosted verification and pending comparisons

| Revision | Hosted observation |
| --- | --- |
| [f321ab8e](https://github.com/mkusaka/renovo/actions/runs/52707174838) | Branch test passed 959 nextest cases with 32 skipped and 310 Python cases. |
| [91861a10](https://github.com/mkusaka/renovo/actions/runs/52707883826) | Branch test passed 968 nextest cases with 32 skipped and 310 Python cases. Ten artifact and five registry-to-worker tests passed. The 1,024-update npm case peaked at 45,027,328 bytes. |
| [1c109628](https://github.com/mkusaka/renovo/actions/runs/52708682913/job/163125263805) | Main test passed 959 nextest cases with 32 skipped and 311 Python cases. The same grouped npm case peaked at 44,544,000 bytes. Separate hosted reference checks remain required. |

Subsequent changes require fresh hosted verification. The npm workspace
capture matched 26 cases using the npm resolver. The frozen replay also
checks the planner's job ownership and holds. Cargo membership now follows
in-tree path dependencies and checks inherited keys. The offline metadata
control needs the Rust toolchain in CI.

The Docker comparison now covers 631 cases. Running the pinned TypeScript
parser and comparator with local string and regex helpers reproduced all
631 upstream expectations. The full upstream run and Rust edits are
separate gates. Six calendar choices, two input bounds and two precision
decisions remain explicit differences. A NuGet manifest hold protects
unverified companion locks. It does not implement lock regeneration.

Private process checks, worker descriptors and signed-candidate parsing
need the hosted and deployment checks in addition to fixture tests.
The local release subset passed 55 tests including archive and ELF checks.
No live promotion or approval is recorded here.

### Main verification at 1c109628

[CI](https://github.com/mkusaka/renovo/actions/runs/52708682913),
[reference checks](https://github.com/mkusaka/renovo/actions/runs/52708682995)
and [both Linux preview builds](https://github.com/mkusaka/renovo/actions/runs/52708682892)
passed. Replaying the release checker with commit-filtered workflow records,
run details, job lists and main from GitHub accepted the six required jobs
at attempt one. The workflow-specific list endpoint was unavailable in
this environment. This replay does not replace the pre-signing review.

- Line coverage was 31,642 of 34,910 (90.64 percent). Function and region
  coverage reached 92.65 and 87.20 percent. The earlier subprocess timeout
  failure did not recur. All 15 bounded Kani harnesses passed.
- The manifest, registry and lock campaigns completed 426,476, 1,085,803
  and 321,371 runs respectively. Each ran for 91 seconds.
- The old Docker matrix matched 609 of 617 cases. Six calendar cases and
  two bounds cases differed. The public capture validated 16 pairs.
- Grouping worker peaks measured 6,252 and 471,452 KiB for Renovo and
  Renovate across 21 requests. On the dense fixture the respective
  peaks were 6,756 and 764,828 KiB across five requests. Both sides
  returned the expected groups. This excludes orchestration and installers.
- The native preview builds reported matching SBOM digests and a highest
  GLIBC requirement of 2.39. Both reported no DT_RELR requirement.
  The push skipped review, signing, signature verification and pair
  verification. The release decision remains no-go.

These results apply only to this main revision. Later workspace, provider,
credential and budget changes require new verification.

### Follow-up checks on 2026-12-30

Replaying the same two upstream trees against the local fixture inventory
found one modified manager and three modified datasources with exact
fixture IDs. No changed manager or datasource lacked a matching ID. The
scheduled summary now reports added, removed and modified counts separately
for mapped and unmapped IDs, without printing unreviewed path names.
The matrix covers examples only. Review changes to grammar, credential
scope and lockfile semantics even if every name matches.

[The branch test](https://github.com/mkusaka/renovo/actions/runs/52714151767)
passed formatting and Clippy, then stopped at an outdated assumption that
a five-component Docker tag must be rejected. The corrected integration
test requires one dependency with the literal five-component tag intact.
The replacement run must still exercise planning, editing and convergence.
The wider comparison retains the six explicit calendar, two upper bound
and two exact numeric ordering differences recorded in the provider guide.

### Scope, publication and release checks on 2026-12-30

The release decision remains **no-go**. The following evidence is scoped
to the stated inputs and does not replace the hosted candidate checks.

- P2–P4. An isolated frame exercise with ohm-rust and mold covered
  incremental growth. The socket probe observed one excess byte after a
  16 MiB response and reaped the stalled peer. The new dispatch checks
  count manifests and existing locks before any authorization. Physical
  memory accounting and the surviving-helper check require the isolated
  worker lane.
- P5–P7. All ten numeric constraint expectations matched node-semver
  7.8.6. These include partial endpoints, unions and explicit caret
  ranges. The local npm 11.21.3 probe returned the expected workspace and
  lock precedence on 29 cases. The pnpm 11.25.0 catalog exercise covered
  six inputs. Pinned provider replay remains a separate check.
- P9–P12. The independent Ruby lock audit covered 21 declarations,
  89 specifications and 122 edges. Changing each edge to an impossible
  constraint in isolation caused 122 rejections. The two public Actions
  histories have 14 head-bound check runs but no reviews. They cannot
  demonstrate a deployment approval. GitHub status and draft requests
  now require a reviewed numeric bot ID. Staging an administrative
  migration requires regenerating the exact change against its base.
- P13–P15. New cancellation controls enumerate 2,048 FIFO histories.
  The scale gate starts four planners together and compares every output
  with its serial reference. A synthetic echo process exercised the harness
  only. See the benchmark guide for the distinction between summed child
  peaks and aggregate resident memory.
- P16–P17. The public npm shadow now reconstructs each group against a
  reduced catalog before an empty replan. Replaying the repository and
  workflow ID checks on the main revision 1c109628 accepted the six
  previously recorded job IDs. No signing, release, production shadow
  or activation has taken place.

### Local native exercise on 2026-12-30

The Linux debug executable with SHA-256
`cfb41afedf7800dca55f68fa141354c8fc984567f19225578ce9c4840aa33756`
was built with ohm-rust 1.100.0-18 and mold. These measurements describe
that binary, without a reproducibility or release claim.

- The hash-checked upstream SemVer and Docker modules supplied the reference
  results. Ten range filters matched. Of 631 Docker cases 621 matched.
  The remaining ten agreed with the reviewed difference categories.
  Every selected Docker tag passed an exact patch and empty replan.
- The npm workspace replay passed 29 cases. Local pnpm 11.25.0 passed
  six membership cases and two frozen installs. The Ruby snapshot
  produced 21 direct declarations, 89 specs and 122 edges. Independently
  replacing each edge constraint with an impossible one led to 122 holds
  by both the native and Python verifiers.
- The expanded loopback TLS harness used synthetic credentials. Its 47
  invocations produced 31 HTTP requests. Controls included cross-manager
  denials, cancelled reads, rejected challenges and mismatched authorities.
  The separate anonymous plan harness passed seven cases.
  The provider protocol passed 12 wire cases and 16 recovery cases.
- Four simultaneous planner invocations returned the same bytes as the
  individually audited 4,096-update sparse and dense plans. Each reported
  27,840 KiB via wait4. Identical values can reflect launcher memory.
  The sum of 111,360 KiB is not a measurement of shared or cgroup memory.
- Public metadata for tslib and compare-versions supplied 47 and 37
  versions. The package-scoped CLI reader, planner and two edits yielded
  an empty replan. The environment-cleared live transport could not
  resolve the public registry locally. The pages were fetched separately
  without registry credentials. The private namespace rehearsal and
  production worker limits still require the hosted environment.

Both local Clippy attempts ended with SIGKILL. Formatting passed for the
integrated verification tree. Neither observation replaces the final
main CI result.

The local integration selection ran 165 tests in 13 Nextest binaries
with 165 passes and two environment-dependent skips. The library test
compilation was interrupted under memory pressure. This selection includes
the five-component Docker regression, planner roles, protocol, registry,
Git, migration, workspace and lock graph checks. The complete workspace
suite and isolated worker tests remain required on CI.

The public lunox and remelt Cargo replay checked 15 unchanged edges and
nine transitive packages. The generated 256-approval request succeeded
and 257 failed. Public Yarn development pin transactions preserved the
checkout and reused the reviewed commit for 11 pins in SHA-1 format and
10 pins in SHA-256 format. The public Bun graphs did not supply artifact
receipts. Their read-only audit confers no write authority.

The workflow update used pinact 5.0.2 and refreshed install-action in all
three workflows. All six unique tag resolutions and all 19 references
were checked. The offline syntax check and full workspace formatting
check passed before submission.

### Dispatch preflight and rollback consistency

The verification runs [52719797162](https://github.com/mkusaka/renovo/actions/runs/52719797162)
and [52720435308](https://github.com/mkusaka/renovo/actions/runs/52720435308)
stopped at the scoped batch assertion. The initial simulation
incorrectly inferred twelve switch claims from the dispatch callback
count. The CLI persists its one-shot marker earlier. See the hosted
follow-up below. The dispatch campaign also injects a zero byte charge
on invalid frames.

The local script suite passed 397 tests after correcting the switch
simulation. Workspace formatting passed. Hosted verification of the Rust
assertion, rootless host projection and publication owner checks is pending.
Neither the simulated switch nor the GitHub response fixtures demonstrate
a successful production promotion.

### Local integration and overlapping planner measurements

The single-threaded compiler override allowed the selected Ohm integration
build to finish. Nextest ran 181 tests across 16 binaries with 181 passes
and 17 skips. The debug CLI matched all 120 Go path-major observations
and replayed 81 group patches over 92 declarations in nine public
snapshots. Synthetic checks covered 40 descriptor boundary cases and 36
Podman policy and inspection controls. They exercise the driver without
providing evidence of kernel-level worker isolation.

Three [overlapping planner measurements](benchmark.md#concurrent-planner-memory)
observed 30,127 to 33,371 KiB of total proportional set size. All four
outputs in each trial matched the audited serial reports. The release
checker accepted the twenty required step observations in the six jobs
from CI run 52708682913 and reference run 52708682995. These are historical
step records only. Final main validation and signed promotion remain open.

### Offline route, policy and platform verification

Local Ohm compilation of the complete library test binary was killed by
SIGKILL even with one compiler thread. A temporary copy with unrelated
unit tests excluded passed all 48 selected tests, including the prior
scoped dispatch failure and the Bundler source check. The regular CI
test selection is unchanged. The dispatch mutation run killed all 22
mutants. An independent compile of the scheduler ran three tests including
393,216 model steps across six capacities. The model compares FIFO order,
selective cancellation and free bytes against a wider live-cost sum.
These runs do not prove arbitrary histories.

Restricting backend and linker threads let a subsequent debug CLI build
finish. The following checks used the same build, before importer inventory
diagnostics. They give no evidence of production credentials, writes or
a completed release.

- The lookup dry run passed 333 cases including all 150 supported pairs
  in public and bearer modes. It needs no bearer or transport.
- The extracted current value and dependency role selected the same files
  in 108 grouped and 108 individual comparisons with JSONata 2.2.1. The
  package bytes matched the upstream lock digest. Major/minor partitioning
  was disabled for this comparison so the group name measures rule selection.
  Full Renovate integration is checked separately in the reference workflow.
- The pnpm checks refused all six mutated public peer contexts. Both
  original locks retained their three and seven pins. Depth eight and
  4,096 references passed. The next values failed. The eight membership
  decisions matched local pnpm 11.25.0. CLI membership controls included
  154 accepted and 28 rejected policy scalar cases.
- Public Cargo and Go snapshots supplied 16 local Git transactions across
  SHA-1 and SHA-256. Checks covered conflicting and symbolic refs, held
  staging and restoration. The platform readers passed 37 GitLab cases,
  eight Azure controls and 44 observations derived from two historical
  GitHub pull requests. No remote publication was attempted.

### Admission, artifact and release regression checks

- The local CLI accepted 65,535 and 65,536 bytes of route input and
  refused 65,537 with no stdout. The original Rust test's literal width
  exceeded the formatting limit. A dynamic width compiled but panicked
  in a standalone reproduction. The test now constructs the frame with
  byte-vector resizing. Earlier Clippy checks do not cover that final test.
- A refreshed build passed 17 private scope controls and their 17
  replays. Positional controls failed without consuming a claim. Invalid
  policies, routes and bindings consumed one claim. Neither path started
  a worker. All 333 route checks passed again. A driver timeout was
  increased from ten to fifty seconds for the repeat during compiler
  contention. Production deadlines did not change.
- npm 11.21.3 preserved a relative file locator in a synthetic updated
  lock. The new validator rejected that output. The offline trials used
  a synthetic container transport. They covered eight real npm resolver
  trials, nine locator fixtures and eighteen mixed-manager cases.
- Local pnpm 11.25.0 generated two offline workspace locks. The CLI
  accepted both inventories and flagged eight mutations. Three public
  snapshots and nine more stale importer controls kept shared lock writes
  disabled. The shallow and deep 1,000-member report digests did not
  change after reusing common marker ancestors. Timing was too variable
  to support a speedup claim.
- Both the Rust provider and the synthetic Node launcher passed fifteen
  wire checks including signed zero rejection. The isolated upgrade tests
  now cover a failed directory sync and retry. An unremapped debug build
  was deliberately refused by the preview path check. No preview archive
  was published, no signature requested and no production switch made.

### Integration checks and known differences

A local Ohm Clippy invocation with all workspace targets, all features
and warnings denied passed after limiting backend and linker concurrency.
A later Nextest selection ran 98 tests with 98 passes and 16 skips,
including exact route frame sizing, owner inventory and the registry
mutation smoke test. Separate Python discovery passed 417 tests after
reloading the corrected CRLF fixture. These observations predate some
later changes and cannot certify the current tip.

The updated substring matcher matched 96 literal comparisons against
JSONata 2.2.1. The digest editor matched 30 Dockerfile and Compose
cases, correcting 22 prior errors including apparent downgrades from
lexical ordering. This repair does not alter the six strict calendar
differences, two parser limits or two JavaScript number precision cases
in the pinned Docker replay. Grouping and registry behavior outside
these comparisons remain subject to reference testing.

The earlier CLI accepted all 53 synthetic object-shaped registry pages
when a key was repeated using its escaped spelling. The shared decoder
now rejects a repeated key before parsing its second value. The
post-change registry matrix and latest platform checks remain pending.

### Reverification and hosted evidence on 2026-12-30

- P7. The pinned pnpm 11.29.1 rehearsal passed on retry at the original
  deadline, including two byte comparisons, two frozen offline checks,
  eight membership cases, ten importer cases and six peer cases.
- P10. The native CLI matched the strict and portable calendar policies
  in 48 assertions. The unfiltered upstream comparison remains separate.
- P11. The approval store now retires obsolete scopes between complete
  plans. An incomplete plan cannot release a grant. The executable
  adapter uses synthetic verified evidence. A trusted event source
  remains necessary for deployment.
- P13. One local selection passed 71 of 72 cases. The OCI descriptor
  regression ran against a build predating the new object guard. The
  next compilation was killed by signal 9. Keep this regression open
  pending a consistent rebuild. An earlier verification branch at
  6403246c failed the simulated approval marker check for invalid input.
  The first attempted repair incorrectly treated NUL
  rejection as occurring before the claim. See the correction below.
- P17. All 19 release-focused Python tests passed. The step validator
  accepted the 34 required steps from the six successful jobs of
  CI run 52708682913 and Reference checks run 52708682995 at 1c109628.
  Only step metadata was replayed. No current main approval, artifact
  signature or production activation is implied.

### Cross-manager replay and runtime checks

- P7. An offline pnpm 11.29.1 experiment confirmed importer sort order
  for eleven rows. It exposed a separate package-key difference for
  prefix siblings such as `demo` and `demo-a`. The renderer now orders
  package and snapshot entries with the separator and keeps importer
  keys in plain name order. The new proposal remains offline only.
- P13. The output and worker input tests detected 14 and 12 mutations
  respectively. A separate Python discovery passed 423 tests before the
  latest mixed workload and frame source checks were added.
- P14. The standalone retry replay passed 14 scheduler tests and one
  concrete restoration test, including 10,240 enqueue rounds with two
  independent permit refund threads. The thread schedule is uncontrolled.
- P15. A [mixed manager observation](benchmark.md#mixed-manager-contention)
  verified the outputs of four overlapping plans and sampled 31,855 KiB
  aggregate peak PSS. The executor did not expose worker cgroups.
- The next full Clippy attempt ended with signal 9 before a successful
  build. Hosted jobs and updated native tests remain necessary.

### Additional reference checks

- P5. A standalone Ohm build of the literal predicate parser and evaluator
  matched 296 string-comparison results from JSONata 2.2.1 over 37 rows
  and eight expressions. This comparison did not run deserialization or
  Renovate package-rule merging. Six predicates were added to the pinned
  package-rule comparison.
- P9. npm 11 reported a local peer error for both required and optional
  peer edges shadowed by an independently reachable child. None of the
  244 peer declarations in four public snapshots had that layout.
- P10. The [Docker controls](providers.md#docker-differential-replay)
  include a checkpointed local replay. Separate native and pinned
  expectations passed. There were 653 matching choices in 691 cases.
  This does not establish full upstream filtering or registry parity.
- P12. The reviewed inventory now binds 4,865 upstream paths to object
  IDs. A comparison with the observed 4,869-path tree reported ten
  changed roots. The pinned revision is unchanged.

### CI and interoperation follow-up

- The older scope-path verification job 163187104531 passed on its
  verification branch. Preview job 163227753231 at 53fcb9ea rejected
  two byte character slices under stable Clippy. The correction at
  d3fd01a3 uses byte strings. The subsequent workflow policy changes
  at 13d28e1f are preserved. Running `pinact run -u` on a verified
  copy with the new minimum age policy left the workflows unchanged.
- A local Ohm check of the library, CLI and 14 integration test targets
  completed with the inline winner change. This is type checking.
  Later changes including the latest dashboard scope and scheduling
  additions still need integration coverage and hosted Clippy.
- The synthetic Node Bundler peer matched the Rust comparison client on
  two sequential edits. Both Python bridge tests passed. The full
  upstream import and comparison remain part of reference verification.

### Hosted preview and private rehearsal correction

- At 13d28e1f, [preview run 52740286382](https://github.com/mkusaka/renovo/actions/runs/52740286382)
  passed stable Clippy and 1,138 Nextest cases on each Linux architecture
  with 34 skipped per architecture. The OCI descriptor and escaped duplicate
  field regressions passed. ARM64 passed 433 Python tests. Both native
  rebuilds reproduced their respective outputs offline. Both reports
  agreed on 21 baseline cases and the lockfile-derived CycloneDX digest.
  The jobs skipped upload and signing.
- Reference job 163231513535 failed in the private rehearsal. The CLI
  consumes an approval immediately after policy matching, before the
  dispatch input check rejects a NUL in the lock. A rejected frame can
  therefore leave a durable marker without reaching the dispatch
  callback, resolving credentials or launching a worker. The rehearsal
  checks that marker and reports fixed failure categories only.
- Local fixture runs with 00dc5db9 and 09c44f0f confirmed 11 normal
  and 14 switch claims, four invalid inputs and three switch replay
  denials. These are prior binaries with synthetic services. Thirty
  targeted script tests passed. A separate isolated Ohm test build of
  registry, JSON and versioning modules passed all 17 tests. The npm
  ordering oracle agreed with the prior binary on 256 combinations
  of policies, history sizes and input orders.

### Follow-up on isolation, compatibility and release evidence

At 14f1fc32 the [CI](https://github.com/mkusaka/renovo/actions/runs/52743177082),
[reference](https://github.com/mkusaka/renovo/actions/runs/52743177213) and
[preview](https://github.com/mkusaka/renovo/actions/runs/52743177078) runs
were queued. The local Python suite passed 448 cases at that stage.
The [verification branch](https://github.com/mkusaka/renovo/actions/runs/52744000628)
at 73d0582 adds concurrent cgroup observations, pnpm controls, split
conditions and signer checks. Later changes require their own validation.

- P3 and P4. The known npm, RubyGems and crates.io origins now require
  matching identities before credential resolution. A local Ohm build
  of the route and grant validators exercised 600 combinations. The
  private fixture additionally checks eight sampled cleanup identities
  and two batch-wide preflight refusals. Both native child rehearsals
  passed on the older binaries using synthetic runtimes. Actual concurrent
  cgroup placement still requires hosted observation.
- P5. Isolated Ohm group tests covered exact split components, aliases
  and invalid calls. The bounded negation path matched JSONata 2.2.1
  on 180 cases across roles, aliases and current values. Four more
  pinned branch-template cases and four matcher selectors await the
  complete Renovate replay.
- P7 and P9. The [pnpm exercise](pnpm.md) used pinned pnpm 11.29.1,
  previous CLI planning and the current isolated Rust approval code.
  Two frozen installs passed. Six workspace checks exercised the member
  path, manifest and aggregate limits. The same historical public npm
  lock validated 164 records and 226 edges with its original manifest,
  while the renamed manifest remained held. Six peer and identity
  controls and a stale digest were refused.
- P13 and P14. Local workspace formatting passed. Full all-target
  Clippy was killed by signal 9. A direct Ohm Clippy metadata run for
  the library passed. The [refund model](../verification/README.md#refunds-across-an-arbitrary-check-to-debit-window)
  passed four invariant queries and four controls in Z3 4.13.3. It
  concerns arithmetic under stated ownership assumptions.
- P16 and P17. The [recovery rehearsal](recovery.md) passed with
  temporary revisions and synthetic attestation responses. A later
  selection passed 48 tests with a required pair approval on promotion.
  Both signing and caller workflow identities must match. An approval
  for one attempt cannot authorize a different attempt. No production
  signature, publication, promotion or recovery was performed.

### Expanded route and scheduling checks

- P0. Locked offline Ohm metadata identified 95 registry components in
  the product and 98 in the fuzz harness. The inventory checks common
  declarations and records three additional fuzz dependencies separately.
- P3. Previously ten incorrect Docker metadata routes passed the offline
  route check at 00dc5db9. The revised router rejected them and accepted
  nine expected plain routes plus the public Quay query. A local Ohm
  test build including the broker, channel, registry and lookup modules
  passed 59 cases. It excluded the full private supervisor, its file
  binding socket test and the TLS suite.
- P7. Sixteen offline Cargo metadata comparisons matched the isolated
  workspace planner on default member selection. Shared lock ownership
  still includes members outside the default selection.
- P11. Two pinned public pull request histories passed 21 SCM and ten
  lifecycle checks each through the prior CLI. These replay lost
  observations and withdrawals without performing public writes.
- P13 and P14. All 18 scheduler mutations and two additional window
  mutations were detected on separate clean baselines. The standalone
  retry suite passed 15 tests and the concrete pair replay passed.
  The new threaded test exercised 512 refund subsets at two capacities.
  A later attempt at a combined Clippy metadata run ended on signal 9.
  Hosted checks remain necessary.

### Dispatch ownership and local reruns

A tracked dispatch now holds a reservation on its ledger through worker
join. An independent dispatch sharing that handle cannot pass an empty
ledger check during the first authorization callback. Manual records
cannot interleave with that batch. Three local Ohm tests of dispatch,
scheduler and ledger code passed with a single-manifest harness and a
stand-in for the runtime. They do not establish a cap across separate
ledgers or verify a live Podman cleanup.

Of 452 Python tests in a local run, 450 passed and two subprocess tests
timed out at their existing 10 and 15 second bounds. Both passed on a
separate unchanged retry. The later dependency and mutation test selections
passed four and six cases respectively. These results span multiple
revisions and are not a single clean final CI run.

### Workspace, dashboard and operator checks

- P9. An isolated workspace and Yarn graph build passed 55 cases. The
  offline Yarn 1.22.22 CLI classified seven local link scenarios as
  expected. These independent runs do not replace a joint comparison
  using the final CLI. Workspace publication remains disabled.
- P11. An isolated build of the reconcile modules passed 34 dashboard
  and lifecycle tests. The test CLI disabled unrelated network access.
  JSON from the old binary exercised unchanged, manually edited, foreign
  and restored state transitions. This does not exercise SCM writes.
- P17. Twenty release client and receipt tests passed on a retry after
  a 15 second timeout. The optional native receipt comparison binds
  both archive hashes to the reviewed pair. This comparison does not
  independently authenticate the build logs.

### Integrated builds and subsequent local probes

[The earlier verification branch](https://github.com/mkusaka/renovo/actions/runs/52740994039)
passed its test job at `863a9493`. On main at `91cf5d04`, the
[x86-64 candidate](https://github.com/mkusaka/renovo/actions/runs/52747294479/job/163255137617)
passed Clippy, Nextest (1,167 passed and 34 skipped), 456 Python tests
and an identical offline rebuild. The [SCM observation](https://github.com/mkusaka/renovo/actions/runs/52747294625/job/163255134165)
also passed. These results do not include the changes below. The local
full crate check was killed by signal 9. The
[hosted integration run](https://github.com/mkusaka/renovo/actions/runs/52750794517)
covers changes through `35ca82cf` only.

- P2 and P6. The wire probe now sends 18 requests in both directions,
  including three nested unknown-field controls. Twelve Rust tests used
  the production deserializers with a substitute npm backend. Five
  Python wire tests passed. Go and NuGet peer probes each extracted
  three dependencies and edited two, with zero second-pass edits.
  Supporting adapters were substituted during these pinned module probes.
  Full import and independent runtime compatibility remain separate gates.
- P3 and P4. A held launch ledger rejects two attempts without spending
  the pin. Malformed requests spend their pins. The regular and switch
  rehearsals recorded 15 and 18 claims on the previous native executable
  with synthetic tools. All 31 focused Python tests passed. A shared
  supervisor budget now bounds participating dispatches before file
  access or claim. Separate processes still need an external resource cap.
- P5 and P12. Three major-version policy projections matched the pinned
  rules. Sixteen cases exercised equivalent explicit rules in the older
  CLI. Ten annotation presets matched upstream expressions on 14 literal
  names and versions. An isolated build passed nine annotation, Biome
  and matching tests using a reduced preset dispatcher. Four Biome
  schema values matched a JSONata 2.2.1 probe. Integrated reference
  parity still needs the hosted replay.
- P7 and P15. Internal dependency filtering precedes lookup, shares a
  workspace discovery pass and retains raw extraction. In five paired
  runs with 8,192 members and 32 dependencies, median thread CPU time
  dropped from 442.60 to 285.75 ms and secondary rows from 8,193 to 32.
  Mixed and sparse workloads were slower in these samples. The
  concurrent sampler collected 67 complete sweeps with four matching
  output digests and peak summed PSS of 30,726 KiB on an older binary
  with synthetic internal releases. Replay the new CLI without those
  releases before drawing performance conclusions.
- P8 and P11. Isolated reconciliation passed nine GitHub, 26 GitLab and
  24 GitLab status examples with external calls disabled. Six GitHub
  tests covered parent, tree, base and actor checks. Twenty Python tests
  and 130 synthetic response traces exercised publication rehearsal.
  The local namespace could not open a routing socket. No live write or
  full cross-build rehearsal is inferred.
- P9. The read-only Go checksum inspector resolves tool ownership by
  longest module component prefix. Six isolated Rust and nine Python
  tests passed. The inspector accepted 4,096 tools and rejected 4,097.
- P13 and P14. Scheduler replay exercised 540 histories, 3,240 checks
  and six concurrent races. Four mutation controls were detected.
  Z3 4.13.3 returned six unsatisfiable budget queries and six satisfiable
  controls. The bit-vector model covers arithmetic only.

### Registry identity and Docker migration checks

- The local Python suite passed 466 tests. A subsequent Ohm formatting
  check passed across the workspace. Full integration is pending.
- P3 and P10. Public PyPI, NuGet and Packagist routes now check package
  identity. Prior offline CLI probes admitted 9, 12 and 13 mismatched
  synthetic routes respectively. The isolated checks rejected them all.
  Ten origins across 150 manager and source pairs and two credential
  modes produced 202 matches and 2,798 denials. This covers seven of
  48 registry sources with origin-specific validation.
- P9. The npm graph reader now accepts consistent root optional edges.
  Seven isolated tests passed. Arborist 9.9.4 and the reader agreed on
  six of eight synthetic graphs. Two overlaps remain rejected locally.
- P10 and P12. The read-only Docker ordering inspector passed two unit
  tests with Ohm, mold and warnings denied under Clippy. A local
  comparator replay used the pinned TypeScript Docker module with
  support helpers substituted. All 691 existing pages and 9,000 seeded
  marker pages selected the same tag or absence. This separate audit
  leaves 38 native planner differences on the existing 691 pages.
  The full upstream driver and integrated CLI still require hosted replay.

### Scope, lock and workload follow-up

- P3 and P4. The private loopback TLS matrix passed with executable
  `00dc5db9ab0b`. Across npm, Bun, Dockerfile, Bundler, NuGet and PEP 621,
  66 invocations produced exactly 24 registry requests. All 30 manager
  substitutions failed before transport. Six active requests stopped
  when their owner sockets closed. The expanded run passed 93 invocations
  with 45 requests. This uses temporary trust, synthetic credentials
  and the host loopback interface. The executable predates the latest
  routing changes. Separate scoped probes rejected 17 misrouted Go
  requests and 23 Terraform substitutions. Both swapped Terraform
  paths failed before store access.
- P7 and P15. An external-only single workspace can skip its secondary
  owner map. A wider candidate-list optimization saved memory but
  regressed sparse CPU time and was reverted. Eight isolated permit
  projections and eight workspace tests passed. Nine compatible public
  TLS cases ran on the earlier binary. Replay on the updated CLI remains
  pending.
- P8 and P9. npm 11.21.3 preserved the four optional-sibling development
  pin examples byte for byte on canonical inputs. The isolated artifact
  replay admitted one redundant exact optional pin and held six cases.
  This does not authorize arbitrary optional-only installations.
- P13. The scheduler driver detected all 18 budget, two refund window
  and eight supervisor mutations, with a passing baseline in each campaign.

### Hosted verification and release audit

- [Verification at 73d0582d](https://github.com/mkusaka/renovo/actions/runs/52744000628)
  passed 1,152 Nextest cases (34 skipped) and 449 Python tests.
  [Verification at 35ca82cf](https://github.com/mkusaka/renovo/actions/runs/52750794517)
  passed 1,186 Nextest cases (34 skipped), 464 Python tests and the
  separate offline worker step. These pushes did not run all main checks.
- [The comparison at 74b35f0f](https://github.com/mkusaka/renovo/actions/runs/52752288590/job/163271998155)
  passed the private worker and publication rehearsal and all three
  live npm lookup tests. The direct public plan invocation then failed.
  In a disposable Linux mount namespace with synthetic loopback TLS,
  one inherited descriptor reproduced the same failure. Direct, inherited
  and cleaned calls made one, zero and one anonymous request respectively.
  The two successful plans were byte-identical. No descriptor target
  was inspected on the hosted runner, so the original cause is unconfirmed.
  The corrected launcher landed at `6a6f168f`. Four isolated supervisor
  tests passed after also moving the public descriptor gate before spawn.
- P3 and P10. The GitHub and GitLab path probes rejected 25 and 36
  substitutions respectively. With the Node.js, JSR and Dart registries,
  the typed tests covered 24 paths on 19 origins. Of 7,200 decisions,
  358 authorized the intended route and 6,842 rejected a substitution.
  This covered 17 of 48 sources. The checks used synthetic requests.
- P5 and P7. An isolated configuration build checked 702 explicit
  manager cases and six preset projections. All five matcher driver
  tests passed after retrying a Node help command timeout. The native
  planner and pinned matcher still need the current full replay.
  Nine internal package identities across five policies matched 45
  upstream skip decisions with helper adapters. Two compatible public
  TLS policy examples made two anonymous requests each on the old CLI.
- P9. Cargo generated five offline lockfiles including a second version
  of the same transitive package. The graph inspector rejected unqualified
  and wrong qualified edges. The canonical five-package update matched
  Cargo output byte for byte. Changing the manifest registry, the lockfile
  registry or both failed even after regenerating approval digests.
  The Rust checks used the isolated graph driver. NuGet snapshot holds
  passed 15 cases plus eight checks at each Git object width.
- P17. The [installation audit](release.md#recheck-the-installation-after-main-promotion)
  compares an installed binary with the reviewed build receipts and
  rechecks main without running the installed program. All 65 release,
  archive and activation tests passed with synthetic approvals. Two
  fixture client processes previously exceeded 15 seconds. Their parent
  test now allows 90 seconds. Production request deadlines are unchanged.
  This is not a signature verification or production deployment record.

### Reference, provider and solver checks after the public lookup fix

- [CI on 6a6f168f](https://github.com/mkusaka/renovo/actions/runs/52754051962)
  passed 1,208 Nextest cases with 34 skipped and 469 Python checks.
  [Both native preview builds](https://github.com/mkusaka/renovo/actions/runs/52754051931)
  passed. The signing and approval jobs were skipped. The restricted
  [reference run](https://github.com/mkusaka/renovo/actions/runs/52754051939)
  passed the public lookup but failed the Compose and disposable peer
  comparisons. The other reference jobs were cancelled.
- The pinned Compose extractor visits services before extensions. An
  isolated Node replay of its mapper over projected service records
  returned PostgreSQL before Debian. The revised comparison asserts both
  this order and Renovo's source order. Both drivers now expose fixed
  failure codes without publishing child output. Full replays remain open.
- [The first branch check](https://github.com/mkusaka/renovo/actions/runs/52757492735)
  caught an obsolete rejection of a boolean manager switch. The
  [second check](https://github.com/mkusaka/renovo/actions/runs/52758427383)
  passed the Nextest step after adding positive and wrong-type controls.
  The matcher driver also exercises eight preset combinations from a
  disabled base, including a child override and a path reset.
- P2 and P3. A mixed pip manifest previously sent local custom edits
  to the peer. The new audit checks both application orders locally and
  sends only native edits. The isolated registry checks now cover 26 of
  48 datasources with origin-specific contracts and pass 424 authorized
  and 10,076 denied route decisions. These are synthetic routing checks.
- P9. Nine offline Cargo resolutions include a shared Unix and Windows
  declaration and repeated explicit default-feature opt-outs. All six
  targeted Rust tests passed with Ohm and mold. The repeated setting
  must agree with the workspace and the bound set of members.
- P17. A synthetic activation receipt now passes the independent installed
  binary audit. The local Python suite passed 479 tests before the new
  switch and failure-code controls. Another local workspace check was
  killed by signal 9. Hosted checks remain necessary for the integrated
  build. Real signatures, operator approval and deployment are outstanding.

### Integrated lock checks and peer diagnostics

- The [verification branch](https://github.com/mkusaka/renovo/actions/runs/52758427383)
  completed with 1,236 passing Nextest cases, 34 skipped and 478
  Python checks. This includes isolated worker checks and predates
  the subsequent lock buffer and logger changes.
- [Scheduler verification](https://github.com/mkusaka/renovo/actions/runs/52759950881)
  passed at 7d138027. The replacement run superseded the queued jobs.
  A selective replay of the pinned npm extractor with 202 verified
  packages reproduced the uninitialized logger warning. Initializing the
  logger before the manager imports preserved the response bytes and
  cleared stderr on nine vectors. The local replay substituted empty
  generated defaults. Full pinned comparison remains required.
- P8 and P15. Five isolated Rust checks passed, including identical
  manifest and lock buffer addresses after validation, missing payload
  rejection and the exact escaped JSON limit. The [focused measurement](benchmark.md#lock-validation-and-ownership)
  reduced median peak RSS from 25,036 to 9,808 KiB on two padded 3 MiB
  locks. The historical CLI rejected the new candidate control as
  expected. Optimized full CLI evidence remains pending.

### Additional integration work after a40817ef

- P2. With logger initialization the pinned npm subset passed all 18
  strict wire vectors at the original deadline. Mixed pip and regex
  fixtures matched six intermediate states with fixture adapters.
  A fresh complete reference run remains necessary.
- P3 and P10. The public Typst index streams one row at a time from
  the bounded response. The isolated parser accepted 16 MiB and refused
  one extra byte. Pinned Conda metadata returned 94 versions for the
  exact owner. A different owner was denied. No live index was read.
- P5. Four case-converted segment expressions matched the pinned helper
  bodies with Handlebars 4.7.10. Three isolated Rust tests passed. The
  planner comparison now checks 24 titles and 32 updates.
- P9. Offline Cargo and a focused Git driver confirmed stale member
  holds, five disposable commits and five unchanged retries across
  both object formats. An explicit ancestor must identify the same
  reviewed workspace. A symlink with the original object ID was rejected.
- P13 and P14. A local suite passed 486 Python checks before the latest
  harness changes. Eight mutation source tests and all eight new
  [encoded budget mutants](../verification/README.md#encoded-batch-size)
  subsequently passed their checks. The machine-word replay passed.
  Pinact checked the extended reference workflow without changing pins.

### Integration evidence after the first candidate measurement

- P2. The pinned Compose extractor matched 21 cases with fixture adapters.
  The Dockerfile comparison adds a syntax directive and a stage reference.
  The isolated upstream and native checks used separate runs. Integrated
  comparison is still pending.
- P5. The case helper comparison now covers 26 titles and 35 updates,
  including empty versus missing split segments. The literal split subset
  passed 360 JSONata comparisons. This does not cover arbitrary expressions.
- P8 and P9. Offline npm 11.21.3 agreed on exact root and one-hop sibling
  workspace links. The Cargo rehearsal covered 15 lock generations and
  seven temporary commits with stale holds and unchanged retries. These
  checks used focused drivers and do not replace the full CLI run.
- P10. The incubator archive yielded 60 Jaeger and seven Artifactory
  versions. Public Go module lists use a separate anonymous route.
  A toolchain request without its own grant stops the batch before reads.
  Go version selection used stored replies.
- P15. The [x86 preview](https://github.com/mkusaka/renovo/actions/runs/52761785133/job/163304125306)
  passed the full candidate rejection control and both existing input
  controls at a40817ef. ARM verification remains outstanding.
- P17. Promotion verification now checks mismatched receipts on simulated
  initial activation and upgrade. Six input and five promotion tests
  passed. No deployment, signing or promotion was performed.

### Main integration at a40817ef and subsequent focused checks

- P1 and P2. The [pinned comparison](https://github.com/mkusaka/renovo/actions/runs/52761785157/job/163304120105)
  passed after earlier Compose and peer failures. The later mixed peer
  grants restrict writes to the selected manifest. Individual Cargo and
  npm edits matched. The combined process timed out locally. The npm
  page decoder matched 12 current Rust projections including duplicate
  fields. A historical CLI matched ten of those twelve.
- P3. A separate public permit now admits the exact Go runtime catalog.
  Four focused checks passed including refusal of changed queries. No
  bearer or private module access was exercised. The Go download catalog
  has narrower historical coverage than the pinned website source.
- P8. Offline npm 11.21.3 reproduced all six development link projections.
  Focused tests checked role drift and both Git object widths. The real
  Git rehearsal with a CLI double cannot validate the native graph.
- P10. The pinned Hex capture yielded 19 active releases from 20 rows.
  The focused suite passed 39 tests. The same-name private package was
  denied at the public origin.
- P12. The reviewed tree comparison found three changed reference inputs
  in addition to ten changed roots. All 19 inventory and drift tests passed.
- P15 and P17. Both Linux preview builds and the SCM observation passed.
  The [inspector measurement](benchmark.md#docker-ordering-inspector)
  covers only the read-only comparison. Neither the historical main checks
  nor local checks authorize a subsequent build or promotion.

### Follow-up controls after dd6cb74b

- P2 and P6. Five focused protocol tests and Clippy passed with fixture
  providers. Two full local Python runs had one 15-second timeout each,
  on different peer frames. Both tests passed separately without extending
  the deadline. All 18 strict requests then matched the pinned subset.
  Current-source projections matched 54 local inventory frames. The local
  decoder does not establish upstream manager parity.
- P3 and P10. Focused checks passed on the Go download reader, four
  .NET SDK channels and a Flutter Linux capture with ten stable releases.
  These public routes have no bearer grant. No production credentials
  or running registry services were used.
- P8 and P9. Real disposable Git repositories rejected 24 ambiguous
  workspace cases and accepted four controls across both object formats.
  Typed approval checks covered the npm and pnpm path limits and eight
  malformed Yarn and Bun controls. Focused decoders do not replace a full
  CLI publication rehearsal.
- P11. Local Ohm harnesses passed 52 SCM and reconciliation tests,
  eight GitHub publication and JSON checks and 16 GitLab checks. The
  transport and local Git entry point were substituted. The new checks
  have not been observed on a live host. Production remains on hold.

### Cross-runtime checks and memory follow-up

- P1 and P12. The [reference job for dd6cb74b](https://github.com/mkusaka/renovo/actions/runs/52770565756/job/163333980882)
  passed. The new catalog comparison postdates that run. Local enumeration
  identified 83 static presets, including three held presets. The older
  CLI admitted 80 and produced nondefault assignments under 27 presets.
  This is a smoke check. The 2,160 upstream assignment checks and two new
  case-after-replacement groups still need a hosted comparison.
- P2 and P6. The current Rust admission harness and Python launcher
  agreed across 128 request shapes each in separate processes on retry.
  The earlier CLI accepted the three unsupported extra fields. The
  independent requirements example passed four focused tests including
  16 boundary controls and 11 PyPI metadata cases. See
  [provider measurements](protocol.md) for the decoder-only comparison.
- P3 and P10. A synthetic policy matrix covered 14,400 decisions for
  150 package pairs on 48 paths in two modes through the Trunk change.
  Exactly 449 requests were admitted. Devbox and Orb passed 66 focused
  checks. No private installation was run.
- P4 and P13. Three deployment admission tests passed with substituted
  probes, including a valid two-manager control and rejection before
  launch at all three positional approval boundaries. Eight mutation
  source tests passed. These checks do not certify actual isolation.
- P8, P9 and P15. The [graph decoder](lockfile.md) rejected positional
  requests and preserved the 16 MiB graph and 4 MiB pip input limits.
  In one paired 12 MiB synthetic run, peak RSS fell from 25,900 to
  16,680 KiB. This measures decoding alone. The lightweight benchmark
  launcher passed 12 tests and reported a 7,040 KiB no-op baseline.
  The absolute memory ceiling remains unchanged.
- P16 and P17. The production rehearsal, signing and promotion gates
  remain open. No local or hosted test is a production approval.

### Evidence through the 1f7423d5 verification branch

- P0 and P11. Both [CI jobs on dd6cb74b](https://github.com/mkusaka/renovo/actions/runs/52770565879)
  passed, including a hosted GitHub read against main. The next push
  superseded unstarted fuzz, coverage, proof and preview jobs. Ten local
  focused GitLab checks passed with substituted transport. The live
  GitLab path still needs an operator-approved project.
- P2 and P6. Four of 504 local Python tests timed out on peer processes.
  All four passed in focused retries without changing the deadlines.
  Focused Ruby and pip checks against pinned modules preserved grouped
  edits, comments and line endings. Named requirements profiles were
  checked with the historical CLI. A full current suite is still required.
- P3 and P4. The synthetic authorization matrix now covers 15,000
  decisions for 150 pairs on 50 routes in two modes. A total of 451 were
  admitted. All 7,500 bearer cases also exercised the gateway and read
  proxy entry points. No external credentials were used. The command
  preflight rejected 21 ambient credential variants. Local worker shell
  checks exercised 198 denials, 12 benign controls and four clean shells.
  No hosted proof of these latest worker changes is claimed.
- P5. The isolated selector harness covered first-delimiter substring
  controls and missing role evidence. Six matcher driver tests passed.
  Hosted Renovate comparison is pending for the additional selectors.
- P8 and P9. npm 11 preserved four deeper optional dependency snapshots
  and four explicit floor snapshots offline. Focused Rust checks accepted
  two edits and rejected seven controls for the deeper path, then
  accepted two and rejected six for the floor. The harness used a prior
  manifest editor and a root workspace. The current Git-backed integration
  tests are separate from these isolated checks.
- P14. Local Z3 4.13.3 returned the required 14 unsatisfiable
  counterexample queries and 13 satisfiable controls across three models.
  The Ohm scheduler replay passed 16 scheduler tests, one pair test and
  two supervisor tests. Stable cancellation covered all 224 combinations
  of survivor pair and refund position.
- P15 and P17. The [ec7b9f24 ARM64 preview](https://github.com/mkusaka/renovo/actions/runs/52779243584/job/163363614346)
  passed 1,329 tests with 34 skipped and reproduced both the executable
  and archive offline. The 192-manifest capture reported 20,912 KiB on
  both builds. See the [launcher experiment](benchmark.md#concurrent-plan-launcher-isolation)
  for limits on interpreting the concurrent measurement. The six local
  isolated protocol trials peaked at 3,516 KiB for rejected inventories
  and 10,932 KiB for accepted ones. The release checks passed 18 local
  tests. These results do not complete release qualification.

### Concurrent planning, dependency roles and FIFO progress

- P5 and P12. The isolated configuration harness agreed with the pinned
  matcher modules on 2,796 predicate decisions. Individual monorepo
  selectors and group presets agreed on 958 normalized projections.
  These probes bypass the full CLI and upstream configuration bootstrap.
- P7 and P9. Two pinned public pnpm locks contained 590 snapshots.
  The isolated Rust projection accepted both inputs, pinned seven and
  three declarations respectively, and produced zero further edits on
  repeat. Fourteen changed inputs were rejected. The production CLI,
  complete reference comparison and wider package-manager matrix remain
  separate checks.
- P13 and P14. The new survivor bound was exercised for 511 masks in
  the production scheduler replay. All five targeted mutations failed
  their tests. Ohm and mold passed 17 scheduler, one pair and two
  supervisor tests. Z3 4.16.0 returned the expected 19 unsatisfiable
  and 16 satisfiable queries in four models with a local 240-second
  per-model timeout. The supervisor model did not finish under the
  60-second local limit on the first run. The CI timeout is unchanged.
- P15. Public replay now compares four concurrent reports to their
  serial controls and limits combined peak RSS. The measurement
  threshold is a CI regression control, not production sizing.
- P16 and P17. The release decision remains no-go. No production
  shadow evidence, signing authorization or promotion is inferred
  from these checks.

### Follow-up on manager isolation and migration replay

- P2, P6 and P12. The pinned npm extractor and updater subset reproduced
  two Bun edits and two npm alias edits with no repeat changes on the
  earlier CLI. The Bun fixture is selected by reviewed digest. The peer
  compares alias source identity independently of the manifest key.
  Full hosted replay remains pending.
- P3 and P4. The paired OCI fixture separates the reader and proxy and
  generates synthetic authorization data only in the broker. The optional
  TLS broker passed a loopback curl trial. The resource probe passed
  two healthy and 30 rejection controls in a local shell harness.
  Worker metadata probes now include alternate Cargo homes and the
  modern RubyGems location. Local shell tests do not establish real
  rootless Podman isolation or a production egress policy.
- P5 and P7. The explicit npm versioning path passed two focused Rust
  checks and five Python checks. Snapshot decoding rejected duplicate
  decoded names in both buffered and streaming inputs, including nested
  publication times. Four focused Rust checks and isolated Clippy passed.
- P8 and P9. Cargo replay now includes shared normal, build and development
  scopes and additive development features. Ten offline Cargo solves
  passed in a focused run. npm preserved eight disjoint peer lock graphs.
  The focused Rust harness passed 38 graph and 18 development pin cases.
  An isolated Git rehearsal passed creation, retry, withdrawal and restore
  with a fixture-specific policy adapter. The prior CLI checked both policy
  inputs separately. Integrated hosted verification remains outstanding.
- P13 and P14. The [earlier hosted proof run](https://github.com/mkusaka/renovo/actions/runs/52779243440/job/163363609441)
  verified 16 Kani harnesses. The independent dispatch mutation driver
  missed a module import. The correction passed nine source checks and
  four focused Rust checks. The hosted mutation rerun is pending.
- P15 and P17. Streaming archive creation and verification passed 37
  local checks. In a single 12 MiB trial peak RSS fell from 38,280 to
  13,964 KiB during packaging and from 39,040 to 14,592 KiB during
  verification. The archive and checksum matched. Real signatures,
  promotion authorization and production recovery remain open.
- P11. The GitHub App dashboard adapter joined a synthetic edit to a
  fresh response and passed focused Ohm tests and Clippy. Rejected
  observations left the inbox available for the valid transition.
  A second consumption conflicted and recovery returned the same grant.
  Delivery authentication and independent revision ordering still
  require a trusted controller.

### Offline acceptance probes after ca02ff0d

- P2 and P6. The pinned Actions extractor, versioner and templates
  reproduced three dependencies, two edits and a clean repeat with a
  previous CLI. Sixteen tool cases agreed with the isolated workflow
  scanner. The peer remains read-only.
- P3 and P10. The GitHub page importer accepted 128 pinned responses
  totalling 16 MiB. Adding one byte or one page rejected the whole
  import. A prior CLI selected the final release in the captured list.
  The importer makes no requests and cannot authorize pagination.
- P5 and P12. The concurrent main update included case conversion and
  new pattern selectors. The integrated case comparisons passed 510
  focused checks against JSONata and 24 checks on two npm aliases.
  A prior CLI exercised the report projection with equivalent selectors.
  The hosted test uses the pinned Renovate matcher directly.
- P7 and P9. The lock ownership harness covered ten fixed importer
  outcomes, case variants and the marker budget. The Bundler projection
  passed seven graph checks and 15 synthetic Rake layouts. These probes
  do not validate the installed image.
- P15. The [measurement notes](benchmark.md#bounded-permit-decoding-and-report-replay)
  separate decoder RSS from the Python capture allocation. Twenty-three
  local benchmark, scale and shadow tests passed.
- P17. The [ARM64 test failure](https://github.com/mkusaka/renovo/actions/runs/52786739381/job/163389296300)
  concerned an expected group label. The test now checks the major
  suffix for the Node 20 to 22 update and keeps the exact patch and
  empty replan assertions. A fresh run is required.

### Integrated replay after f719853

- P5 and P12. The isolated Rust matcher agreed on 3,348 decisions
  including source URLs and category arrays. Additional pinned probes
  covered 65 update-type and flag comparisons and 80 compound cases.
  These counts are separate from the hosted end-to-end comparison.
- P7 and P9. The [pnpm observations](pnpm.md) use the CI-pinned version
  with a focused transaction driver. They do not establish general peer
  resolution. The Dockerfile source replay includes a literal fallback
  in a global ARG and rejects ambiguous references.
- P13 and P15. The hosted [dispatch decoder correction](https://github.com/mkusaka/renovo/actions/runs/52782951496)
  passed on its verification branch. The public performance tests now
  check schema parsing on the initial sample and digest-only reads on
  repeats. All eight focused tests passed after integration.
- P16 and P17. Shadow contention is exercised against reviewed inputs.
  The production corpus, independent authorization and signed promotion
  remain outside these local checks. No release has been authorized.

### Reference fixes and checkpoint filters after 373e687

- P1, P9 and P12. The [reference run](https://github.com/mkusaka/renovo/actions/runs/52789165499/job/163397602881)
  exposed a Terraform list passed to an object decoder. The driver now
  envelopes the results. All 13 isolated HCL cases matched. The Dockerfile
  replay of 22 cases admits one precise upstream template failure for a
  self-defaulting ARG. Native patch and empty replan checks still apply.
  Neither result clears the broader Docker compatibility gate.
- P3 and P4. The paired relay now checks each role against the launcher
  namespaces as well as its peer. Nine focused Python tests passed. The
  TLS lane keeps its synthetic trust material inside the rehearsal.
  Container preflight and a hosted run remain separate checks.
- P6 and P10. The Mise probe exercised six pinned frames and 12 companion
  lock cases. A Git tree replay included locks missing in the working
  tree. RubyGems and Unity routing need integrated validation.
- P7 and P9. npm 11.21.3 regenerated the three-member caret chain before
  and after an update with and without dev installation. The fixture
  requires the declared floor to equal the local version. Cycles and
  general range resolution remain outside this profile.
- P11 and P14. Z3 4.13.3 returned seven unsatisfiable counterexample
  queries and four satisfiable controls for the [approval model](../verification/README.md#approval-retirement).
  A focused Ohm test reopened the Linux store across all 64 pairs of
  demand and evidence masks for three groups. Its Clippy check passed.
- P13. The manifest input target covers decoded key collisions and wire
  bounds. A focused replay checked 1,792 flag and length combinations.
  Six tests and the focused Clippy check passed.
- P15–P17. The [ARM run](https://github.com/mkusaka/renovo/actions/runs/52788311365/job/163394693304)
  passed 1,395 Nextest cases but failed two Python benchmark tests.
  After switching their mocks to the streaming entry point, the focused
  suite passed. The [coverage job](https://github.com/mkusaka/renovo/actions/runs/52792204668/job/163408080811)
  and [SCM observation](https://github.com/mkusaka/renovo/actions/runs/52792204650/job/163408081822)
  passed at 373e687. They predate the new profiles. Production evidence,
  signed artifacts and release authorization are still outstanding.

### Cross-workspace and recovery checks after 99ef890

- P3 and P4. File-backed scoped credentials bind to the first manager and
  HTTPS authority. The optional workspace control restricts reuse further.
  Six focused control and credential tests passed under Ohm with Clippy.
  Registry tests included 16,200 route decisions and 8,100 resolver
  checks plus dedicated Unity and RubyGems cases. The six standalone
  cgroup probe tests passed locally. The installed image still needs
  validation with its actual kernel controls.
- P7. The regional probe compares exact seconds around DST boundaries.
  An earlier native CLI matched 600 transition samples and eight grouped
  controls against the local time-zone oracle. The peer probe exercised
  24 plans and 16 patches. The expanded hosted lane remains pending.
- P8 and P11. A publisher receipt can bind the numeric GitHub PR ID and
  number across retries. The live SCM reader checks the entire supplied
  ledger before checking source tips. Focused Ohm suites passed eight
  publication tests and 52 SCM tests. The latter excluded the network
  transport check. Scope validation cannot grant write access.
- P9 and P12. The integrated Docker comparator matched all 9,706 outcomes
  from an isolated pinned class, including 15 crossover cases. A separate
  migration probe checked 680 inputs with 11 overlong winners and 441
  edits. Ordering evidence does not imply full manager parity. The pinned
  HCL subset replay added two legacy registry and three lock cases.
- P15. In the [Git selector experiment](benchmark.md), the median for
  49,920 paths and 256 targets decreased from 36.21 to 18.09 ms on a
  shared host. This measures only companion selection.
- P16 and P17. The [c976516 run](https://github.com/mkusaka/renovo/actions/runs/52794228331)
  was superseded. A [fixed verification branch](https://github.com/mkusaka/renovo/actions/runs/52795298315)
  retains the integrated 9e0f7ed test request. The earlier c3a7de2 local
  Python suite ran 546 tests with two 15-second peer timeouts. Both passed
  on a separate replay at the same deadline. No production or signed
  release claim follows from these runs.

## Public shadow evidence and grouping follow-up

The [comparison job for cee552d](https://github.com/mkusaka/renovo/actions/runs/52796809546/job/163423908700)
reported 27 successful public replay stages. Its separate 16-case public
npm shadow run produced zero differences, warnings or budget violations.
Peak child RSS reached 23,328 KiB and the highest per-case median was
3.216 ms. The largest sum of four child peaks was 69,184 KiB. That sum
does not measure simultaneous memory use.

The overall comparison job failed at the empty-group probe. The native
planner also rejected a slug supplied across update types when only minor
and patch updates had a preset group name. The follow-up keeps the major
update separate and tests that an unrelated setting with identical text
does not inherit a name. The reference matrix now includes major updates.

Public data is eligible for shadow validation. These four npm histories
do not establish the workload mix or resource limits of a deployment.
The optional overlap sampler needs Linux and sufficiently long-running
plans. The release remains on hold pending the phase gates above.

### Public controls awaiting hosted replay

The next verification batch extends public comparisons to Ruby lock
entries, Cargo and Go version decisions, ESLint dependency ages and
historical pull requests. The public manifests are pinned. Constructed
release candidates test the specified decision only. Manager schedules
also need comparison across inherited, overridden and cleared windows.
Clockless development pin planning rejects manager schedules because it
cannot evaluate them.

The worker now stores the first planned update inline. The dense benchmark
compares output hashes across builds before accepting resource observations.
A layout test alone cannot establish peak memory savings. The local Python
suite passed 593 tests. Hosted Rust tests, pinned reference execution and
deployment measurements remain separate checks.

### Public history, operational checks and pending evidence

The four npm major proposals each matched one declaration replacement
in the staged ESLint manifest. Reconstructing the two recorded Yarn
leaf replacements also matched both complete head files. The Go history
driver uses the observed indirect updates from modi PR 102. These local
checks compare pinned source bytes. Hosted jobs still need to exercise
the native planner, graph verifier and patcher against those inputs.

The offline plan-evidence command identifies closed update windows,
unusable catalogs and diagnostics before reconciliation. The caller must
still verify inventory scope, lookup coverage, SCM pagination and artifact
results. PR limit inspection uses UTC hour boundaries. A trusted adapter
can supply the explicit order for selecting ordinary PRs when capacity is
limited. The default remains group name order. A synthetic one-slot
comparison uses the pinned branch sorter.

The sampler now bounds each concurrent report as it arrives. Linux
experiments with four Python children accepted four matching 16 MiB
reports without spooling stdout. They also rejected an overproducing
child and reaped the batch on timeout. Parent CPU use rose in the
synthetic trials. These controls establish output handling only.
Fast public cases can finish with no overlapping memory sample. A zero
sweep count supplies no memory estimate.

A local Python run passed 612 tests through the bounded pipe change.
The release decision remains on hold. No deployment budget, real
signing evidence or production recovery observation follows from
these fixture tests.

### Public Go controls and activation inputs

The local suite passed 613 Python tests through the ordinary PR quota
comparison. The subsequent Go changes passed 17 focused Python tests.
The full run after the Go changes was interrupted before results could
be collected. Rust formatting passed for those changes. Native execution
and complete reference lookup still require hosted validation.

The public activation rehearsal now checks the commitment to the 16
original public pairs before adding synthetic fixtures. A new regression
substitutes a same-size reference and expects refusal. This test awaits
execution. The deployment gate continues to require its independently
reviewed corpus and operating limits.

The [upstream comparison](https://github.com/renovatebot/renovate/compare/f9ee0f07010bbb1d12c10a3119d24c4d916ff114...a17c200591e4e94a9e6413a5ebe3719ee8a90aaf)
covered 25 commits after the pin. The manager, datasource, versioning and
platform registries remained unchanged. The previously recorded NuGet
lock-path behavior still requires a separate compatibility decision.

### Verification of the grouped update fix

[Branch CI](https://github.com/mkusaka/renovo/actions/runs/52810602980/job/163471075032)
passed at `f62c26d` before the fast-forward to main. Nextest reported
1,465 passes and 34 skips. Separate ignored-test invocations reported
31 passes. All 572 Python tests passed. The offline npm, Cargo and
Bundler workers completed. The nine serial shadow controls had no
differences, warnings or budget violations.

| Input | Peak child RSS (KiB) | Elapsed (ms) |
|---|---:|---:|
| 4,096 singleton jobs | 35,184 | 19.368 median |
| 4,096 updates in one job | 36,128 | 14.627 median |
| Four concurrent planners | 84,304 summed peaks | 28.484 slowest |

These measurements precede the inline storage change. Measurements
from other runners cannot establish paired memory savings. The main
reference and preview workflows have separate acceptance gates.

### Public inputs and the deployment decision

The [earlier reference run](https://github.com/mkusaka/renovo/actions/runs/52796809546/job/163423908700)
completed 27 public replay stages. The 16 public npm history pairs
produced no differences, warnings or budget violations. Peak RSS was
23,328 KiB and the slowest median was 3.216 ms. The overall job failed
in a separate grouping check. These observations apply to that build.

Public histories can supply deployment comparisons when they represent
the intended workload. Review the reference independently, bind the
exact inputs and limits, and protect the approved copy from changes.
Public availability does not establish representativeness. The example
limits do not authorize deployment.

At `78b13ee`, all 618 local Python tests passed after verifying the
source files against the revision. This includes the same-size reference
substitution test. Hosted Rust checks are separate.

### NuGet snapshot and Git consistency

Project-only dry runs could accept mixed-case lock filenames that the
tracked Git inventory later rejected. A common scope now selects lock
basenames and project settings for both checks. Unrelated directories
and other project stems remain independent. The group indexes proposed
paths once, so a group with several projects needs a single inventory
scan. Separate groups still scan separately. Formatting passed. The new
CLI cases await hosted execution.

### Main verification at 984cbf4

[CI](https://github.com/mkusaka/renovo/actions/runs/52858728449)
passed 1,501 Nextest cases with 34 skipped and 630 Python tests.
Both NuGet snapshot CLI regressions passed.
[Preview builds](https://github.com/mkusaka/renovo/actions/runs/52858728510)
passed on x86_64 and aarch64. Push builds skipped signing.

[Reference checks](https://github.com/mkusaka/renovo/actions/runs/52858728505)
passed all 16 Kani harnesses, 1,403,262 fuzz iterations and coverage
floors (93.01% lines, 94.31% functions, 90.22% regions).
The pinned comparison passed all 27 public replay stages. Manager
schedule and age decisions matched in 160 and 192 comparisons respectively.
All 16 npm history pairs matched without warnings or budget violations.
Four mixed batches peaked at 17,436 KiB per child and 69,488 KiB for
the largest sum of child peaks. The slowest concurrent child took 2.94 ms.
These observations do not include mixed-batch overlap sampling.

### Next compatibility and recovery checks

The timezone extension adds five policies and eight additional instants
to the public schedule comparison. The Linux sampler checks overlapping
resident memory for different inputs. The activation regression injects
a recovery directory sync failure after removing a staging hard link
and before switching the active pointer. It exercises retry semantics
without simulating a power cut. These changes await hosted validation.

The new Python checks passed 47 focused tests locally. Five runs of the
13 mixed sampler tests also passed. A Python echo fixture exercised
four distinct reports of 2, 8 and 16 MiB each in separate trials. The
sampler recorded 8, 24 and 37 complete sweeps respectively. A combined
1 KiB limit rejected the batch. These controls exercise the measurement
code and do not establish Renovo memory usage.

The Git recovery fixture also creates an ambiguous state with both
direct refs at the same tip. Local Git controls for SHA-1 and SHA-256
confirmed stale lease refusal and exact-tip cleanup while preserving
the recovery ref, HEAD, index and work tree. Native command behavior
in that state remains subject to the public replay.

### Local verification with Ohm and mold

Ohm 1.100.0-18 with mold 2.37.1 passed formatting, all-target Clippy
with warnings denied and 1,507 Nextest cases with 34 skipped. Seven
loopback TLS cases and one paired revocation test passed separately.
The Python suite passed 645 cases including a real child exit after
staging link removal. The new case checks retry without a second rename.
The local namespace publication rehearsal could not start its isolated
network. Keep the hosted namespace checks in the release decision.

Both Git object formats passed local recovery across nine pinned public
projects with 81 updated groups per format. An independent Python
timezone calculation agreed on all 928 decisions for 16 profiles at
29 instants. Pinned Renovate comparison is a separate hosted check.

Across three local mixed runs with the same 984cbf4 baseline and
candidate builds, the four distinct public project plans agreed.
The largest sum of child peaks was 49,664 KiB for each build. The
slowest concurrent child took 10.362 ms for the baseline and 8.080 ms
for the candidate. The fixed run order and small sample do not
establish a speedup. The release decision remains on hold.

### Native and reference evidence for 2b7354e

[Branch CI](https://github.com/mkusaka/renovo/actions/runs/52915834170/job/163824008660)
passed 1,507 Nextest cases with 34 skipped, 645 Python tests, the
rootless sandbox, the networkless worker separation checks and all
three offline lockfile workers. These are verification branch results.

The local Ohm candidate also passed all 27 replay stages using 63
hash-checked public files. Against the pinned Renovate checkout, the
manager schedule comparison agreed on all 928 decisions including
the New York fold and gap. The release-age comparison agreed on all
192 decisions. Four public npm history batches yielded four complete
sweeps. Maximum sampled sums were 12,060 KiB RSS and 5,979 KiB PSS.
A separate local public switch trial installed the baseline, refused
a changed commitment, switched to the candidate, replayed that
selection and rolled back. The test used disposable state.

Two separate frozen x86_64 Ohm builds produced identical executable
bytes, compressed archives and checksum manifests. Archive verification,
ABI inspection and the 21 behavior checks passed. The maximum stated
glibc requirement was 2.39. These are unsigned development artifacts.
Neither this exercise nor the live review of 37 successful steps on
the preceding main revision authorizes a release.

### Recovery and promotion evidence

The standalone public switch rehearsal now exercises stale-state refusal
in addition to the commitment mismatch. Both refusals must preserve
the selected executable. The post-promotion audit rechecks the public
or private input inventory and both native build identities after
the remote review. These tests cannot establish live restoration times
or service-level capacity. A separate Go regression checks the schedule
after pseudo-version promotion to a digest update.

### Dispatch audit and public recovery observations

The [main push](https://github.com/mkusaka/renovo/actions/runs/52858728510)
at 984cbf4 passed the read-only candidate job check on both architectures.
The native log receipts had distinct archive and executable hashes and
the same inventory digest. The upload and signing stages were skipped.
The dispatch path has only simulated job records so far. It still needs a
reviewed manual run and independent archive and provenance checks.

Ten disposable Linux rehearsals with the public npm pairs restored the
previous selector, verified both retained executables and passed both
refusal controls. The rollback interval ranged from 199.857 to 572.473 ms
with a median of 271.971 ms. These observations include the shadow check
and exclude service restart. They cannot establish a production recovery
objective.

The pinned Go comparison now checks ten schedule decisions after resolving
the update type of a single candidate. It covers a Tokyo Monday window
for a pseudo-version digest and an unrestricted patch control. It does
not exercise the full upstream branch lifecycle.

A separate recovery case injects a directory sync failure after the
selector has changed. A retry with the old digest fails. A retry against
the observed candidate also fails while the simulated main ref has moved.
Only a new successful review permits an acknowledgement without renaming
the selector again.

### pnpm workspace age selection

Two members with the same declared caret range and different installed
versions previously failed age-based grouping. The new read-only path
validates each importer against its own manifest and checks the common
lock graph once per owner. Eight decisions agreed with the pinned lock
reader and package rules. Reordering importer blocks preserved both
groups. Missing owner locks and conflicting ancestor locks prevented
the plan. No shared lock edit is enabled by this change.

Run `python3 -B scripts/workspace_scale.py --profile pnpm-age --binary "$BINARY"`
on Linux to exercise 64 importers with 64 declarations each. Half the
members have reached the exact one-day threshold. The other half are one
second short. The profile verifies both complete groups, their checked
files and the shared lock hold. One local Ohm release build peaked at
24,960 KiB RSS with a five-run median of 166.605 ms. This is a synthetic
planner workload with no resolver, registry or SCM operations.

### Local links in verified age inputs

The pnpm age replay covers the same two direct ranges without a link and
with each of three workspace shorthands. The reference reads the local
lock, checks that the link has no registry version, and projects age
rules for the external dependency. The native plan must keep the same
two registry declarations even when an unrelated registry version of
the local package is present. These 32 observations use synthetic
timestamps. A separate regression rejects an unquoted scoped link key.

Two x86_64 offline builds of the preceding importer change produced
identical binaries, archives and checksum manifests. The archive digest
was `d9fb4c199f5b5c75d67677e5d662669653c6171874c587514bd6197339e0a233`.
Both previews used the same host and Ohm toolchain. The ABI check
reported glibc 2.39 and all 21 behavior controls passed. The local
mutation campaigns detected all 92 targeted changes. The public replay
passed all 27 stages. The separate pinned comparison suite completed
with the reviewed Cargo toolchain and pnpm 11.29.1 after correcting the
local tool paths. Passing these checks does not establish production
capacity, a signed pair or deployment approval.

### Recovery after lost responses

The [selector model](../verification/activation_retry.smt2) passed eight
counterexample queries and seven reachability controls locally. The full
Z3 suite passed 44 obligations and 34 controls. The process test covers
four interruption or completion points and a third writer. The dispatch
CLI test uses a clean temporary Git checkout, two inert archives and
simulated GitHub responses. It rejects a changed run attempt and a native
receipt with a mismatched inventory.

A separate disposable local run used the approved 16-pair public npm
corpus and two Ohm release builds. Twelve exits immediately before the
selector replacement reused a single pending link inode. After a fresh
review the replacement consumed that link, and the rollback restored
the earlier executable. This tests process exit on one host. Filesystem
power loss, a production restart and a real signed dispatch remain open.

### Paired permit and public workspace checks

The bounded [paired permit model](../verification/permit_pair.smt2)
adds six proof obligations and six witness queries. The nine local
models passed all 50 obligations and 40 controls. The arithmetic model
covers the stated two-reservation transitions with explicit unsigned
wraparound. Longer queue histories remain open.

The [public pnpm replay](public-replay.md#opt-in-pnpm-workspace-age-replay)
resolved both pinned importers with the reference implementation.
The original workspace stayed on hold for native age rules. Eight age
decisions agreed on a reduced graph with synthetic publication times.
The Python suite passed 685 tests. The [parallel observations](benchmark.md)
include samples taken as shorter cases finish. A sparse overlap sample
cannot establish a production memory ceiling.

### Manager policy, lock ownership and restart evidence

The reviewed Renovate comparison covered 11 fixture policies and five
regressions, with 320 age observations and 320 grouping observations.
The scoped manager case also compared ten npm checks without a release
timestamp. The Rust tests now assert the preset's npm age, independent
manager buffers and explicit GitHub Actions ages. Unsupported manager
age contexts still block inspection. The original public JSON5 policies
remain outside full planning support.

The [standalone lock comparison](public-replay.md) matched all 16
decisions across original and relocated paths. The [scale control](workspaces.md#nested-standalone-pnpm-age-control)
kept 512 independent pnpm entries unchanged beside 256 members of 32
npm workspaces. Only the deliberately updated workspace acquired a
shared-resolution hold.

The [scheduler replay](../verification/queue_history.rs) passed 4,608
two-worker cancellation histories. The [restart rehearsal](recovery.md)
ran 48 fresh local processes through the selected executable. All 16
reports matched the initial reports after the upgrade and again after
rollback. The Python suite passed 697 tests. The dependency review
passed against both locked inventories. The preview still requires
native signed artifacts, independent verification, operational approval
and production recovery evidence. See the [distribution limits](distribution.md).

### Reviewed previews and read-only timestamp policies

Two independent, path-remapped local Ohm builds for
[78019750](https://github.com/mkusaka/renovo/commit/780197502e79a9a1b5df83e12335a47dd486a85150488c57198b107c11b57e21)
produced identical Linux x86-64 executables, archives and checksum files.
The archive SHA-256 was
`2ce06373556d5bbf50f339f5d192246d43091f727ff0141b6a373960adfb22f2`.
The ABI check reported glibc 2.39 and all 21 behavior checks passed.
The comparison used the same host and compiler. Native hosted and
signed checks remain independent requirements.

Nine legacy migration decisions matched the reviewed Renovate wildcard
rules. The [read-only npm comparison](migration-walkthrough.md) matched
12 required and 12 optional observations. The modes differ on two
missing-timestamp cases. The default remains strict. A separate manifest
check rejects unsupported siblings even when extraction skipped them.
The [package recovery checks](recovery.md) exercise a real kernel write
limit, a failed checksum replacement and an interrupted rollback in
a private output directory. The two renames remain separate operations.
The Python suite passed 713 tests. Production acceptance remains open.

A second [two-manifest comparison](migration-walkthrough.md) passed
20 plans and 60 declaration decisions across root and manager buffers,
an ignored package, missing dates and the exact cutoffs. After adding
these controls the Python suite passed 716 tests. The Ohm format and
Clippy checks passed. Nextest passed 1,518 tests across the workspace
in batches with 34 skipped. The documentation test target had no cases.
These results do not cover hosted runtime isolation or production rollout.

### Record filters and public digest comparisons

Against Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, the
[record comparison](jsonata-records.md) matched 19 extraction cases
and 32 rule decisions. The [Pi digest comparison](public-pi-digest.md)
matched 12 projected reviews. The complete policy was rejected on all
three action pins. Shadow storage errors now use a bounded diagnostic
and a nonzero status as described in the [recovery guide](recovery.md).

Local Ohm formatting and Clippy passed. Nextest passed 1,522 tests in
19 batches with 34 skipped. The documentation target contained no tests.
All 720 Python tests passed. These checks leave the hosted release gates
open.

### Public policy migration and package-bound rollback

Two clean local x86-64 builds of
[5028d6a9](https://github.com/mkusaka/renovo/commit/5028d6a981d4223e8e19bc1fac00f4f7eadc15f47e378fc41494109317d1787f)
using the same Ohm compiler produced identical executables, packages
and manifests. The archive SHA-256 was
`ccea1944041f8946c622ee754e83659df6728756c8ab627dd2b175bfe6a242bc`.
All 21 behavior cases passed and the ABI check found glibc 2.39 without
DT_RELR. The [restart rehearsal](recovery.md) checked both packages before
and after a switch from 78019750 to 5028d6a9 and back. All 16 upgrade
reports and 16 rollback reports matched the previous build byte for byte.
Two processes kept open across the switches also returned their original
reports. Reversing the package directories was rejected.

The [migration inventory](public-migration-inventory.md) checked 63 files
across 43 staged snapshots. Both included policies were unchanged after
migration and still held for full planning. A separate
[Pi projection](migration-walkthrough.md#explicitly-disabled-automerge)
matched two plans with explicit root automerge disabled. Ten other
cases remained held, including the unmodified Pi policy.
The [public soak](soak.md) used the earlier 78019750 executable.
These local observations leave hosted signing and production acceptance
open.

After the read-only and rehearsal changes, local Ohm formatting and
Clippy passed. Nextest passed 1,523 tests across 19 batches with
34 skipped. The documentation target contained no tests. All 733
Python tests and all 27 public replay stages passed. Both the replay
CLI and the Actions helper were built from the updated sources.
See the [four-process Linux samples](benchmark.md#local-linux-measurements-for-5028d6a9)
for measurements on the earlier release build.

### Legacy rule conversion and repeated recovery

The [migration walkthrough](migration-walkthrough.md) includes four
legacy selector keys. The comparison reconstructed five Pi package
rules and checked the effective group for runtime patches, development
patches and development minor updates against pinned Renovate.
The repository test validates a config-only branch, reuse of the same
commit on replay, and the change from rejected legacy evidence to a
complete report after migration. An annotated multi-key rewrite stays
held for review.

The [20-cycle recovery run](recovery.md#repeat-the-package-and-process-checks)
used local x86-64 packages 78019750 and 5028d6a9. The driver verified
960 fresh launches and 40 processes spanning a switch. At each cycle
boundary it observed four descriptors and no remaining direct children.
The median cycle took 2,136.15 ms and the slowest took 2,357.817 ms.

Ohm formatting and Clippy passed. Nextest passed 1,526 tests across
19 batches with 34 skipped. The documentation target had no tests.
Python passed 736 tests, and the public replay passed all 27 stages.
The local tests do not provide production authorization.

- 2026-12-31: Second continuation 1778052 branch CI #212 passed all test
  gates; local exact release package and actual interrupted archive
  recovery also passed. Reference #77 on the preceding b5 main was red
  in Z3 4.8.12 constant-array parsing and instrumented NuGet test-child
  profile output; both causes are localized with no change to production
  code or test constraints. See the [acceptance register](acceptance.md)
  and [proof notes](../verification/README.md) for dual-version solver
  evidence, 11 exact instrumented test passes and the remaining hosted
  Reference requirement. Continue all four implementation lanes; no
  phase or overall gate is closed by these successes.

- 2026-12-31: Third continuation integrated the original public table,
  typed post-update and replacement projections, independently verified
  bounded npm lock-only/NuGet graph/Yarn/Go artifact proposals and
  additional versioning profiles. Official stable all-target Clippy and
  1,617 Nextest passed, 34 environment-specific skips retained; 808
  Python cases, provider/dependency inventory and concrete replay passed.
  The preceding main's actual Reference #78 proof/coverage jobs and both
  native candidate #74 recovery builds succeeded; 20 distinct-source
  package upgrade/rollback cycles and expanded Loom/Miri/SMT evidence
  passed locally. See the [acceptance register](acceptance.md) for exact
  revisions, digests and remaining held behavior. Keep four active lanes
  and replace completed/waiting work immediately; prepare the next
  stable versioning, original policy, resolver safety and independent
  performance/evidence slices. No-go remains unchanged.

- 2026-12-31: Branch CI #214 failed one deterministic Yarn fixture check
  under the newer Python gzip OS-header behavior. The exact differing
  digest was reproduced without changing archive contents. Its correction
  preserves the capture, production source and receipt validation;
  targeted tests passed on both Python 3.12.16 and 3.13.5, and the complete
  corrected Python 3.13.5 suite passed 809/809. Do not waive the original
  red workflow; run the corrected child revision through the hosted
  downstream gates while the other implementation lanes continue.

- 2026-12-31/2027-01-01 JST: Fourth continuation integrated seven new
  bounded versioning slices, original-config manifest replacement and
  abandonment previews, Maven/Gradle release-age and older-content
  comparisons, independently reviewed Terraform filesystem-mirror
  artifact proposals and expanded ordinary solver-artifact write
  boundaries. Official stable 1,641/1,641 tests and all-target Clippy
  passed, 34 tracked skips; system Python3.13 823/823 passed.
  Eight selected independent fixed-binary drivers completed exactly.
  C9 production bounded Kani 0/85 and independent npm/Terraform dual
  Z3 proof models passed (17 models, 155/106 queries per solver).
  Preserved performance initial signal and two balanced retests do not
  support a uniform final throughput claim. Wave-three corrected
  #215 passed including the originally red Python environment test
  and subsequent worker gates; normal main fast-forward succeeded.
  Four execution lanes immediately continue with typed Gradle,
  reviewed hash-set Pip, observed floating Actions labels and
  explicit companion/write-boundary review; no acceptance gate closes.

- 2026-12-31/2027-01-01 JST: Fourth verification branch #217 passed
  1,641 selected Rust tests, 823 Python tests and the later hosted
  isolation/worker/recovery steps; exact non-forced main fast-forward
  to 3da816c completed with read-back. Fifth continuation integrated
  source-bound Gradle release qualification, Pip hash-set and real
  uv boundary, ordinary solver companions, and actual floating Action
  tag choices. Corrected targeted integration 121/121, four retained
  skips, Clippy denied warnings; fixed source/native comparison
  suites all matched inside their declared limits (see acceptance).
  The 20 public exact-current npm observations and complete preset
  applicability trace make the remaining original policy gaps
  explicit. Two direct Gradle Kani properties succeeded; the complete
  semantic equivalence property timed out and remains open. Continue
  all four lanes while new main workflows and full fifth integration
  checks remain pending. No overall completion claim.

- 2027-01-01 JST: Corrected fifth continuation complete official local
  Nextest 1,672/1,672, 34 documented skips; all-target Clippy, fmt,
  doc-test and concrete replay passed. Full system Python 842/842,
  official dependency/capability inventory and path-remapped local
  package verification succeeded. The strengthened artifact boundaries
  exposed outdated mixed and public manifest-only expectations plus
  two misplaced audit-only corpus files; the tests now assert both
  the exact holds and the retained verified positive operations, not
  a weaker gate. Repaired final public replay 27/27 passed, prior
  red evidence preserved. Exact optimized reference 54/104 and
  floating labels 22/36+8 holds passed with hosted Node and fixed pnpm.
  The older hosted literal comparison failure is still unexplained;
  numeric-only diagnostics are in place and the full pinned fresh
  reference run is active. See [acceptance](acceptance.md), keep four
  implementation lanes and the overall no-go decision.

### Sixth-continuation targeted implementation and next gate

- The exact fifth-continuation candidate CI #219 passed 1,672/1,672 Rust
  tests, 842/842 Python tests and actual hosted runtime/recovery gates.
  The old actual Reference red remains visible separately; the fresh
  fixed optimized Reference is advancing through its public tail.
- Sixth-continuation combined native targeted 603/603 and Clippy passed.
  Independently reproduced canonical Composer/Bazel/Devbox 30→60,
  coordinate width 19→48, Maven/Gradle age 30/40, reviewed Node 32,
  GHA 22/36, and finite Composite 10 scenarios/14 selected/28 negatives.
  Real fixed .NET single-project restore and new artifact ownership
  checks are independently verified; no external publication authority.
- Three new direct proof harnesses and expanded dual-solver independent
  models are pinned. Snapshot guard memo equivalence is modeled but a
  same-build paired measurement has not yet been taken. See
  [acceptance](acceptance.md) and [the proof ledger](../verification/README.md).
- Continue four lanes through the full sixth engineering gate, actual
  upstream identity/transition gaps and non-regressed performance.
  All overall acceptance gates remain open.

The sixth local engineering gate completed 1,712/1,712 official Rust
selected tests, 847/847 system Python tests, all-target Clippy, doc,
dependency and direct concrete replay. The fresh prior optimized
reference duplicated all preceding comparisons successfully but reached
its outer wall deadline before the final replay result. The last 27
stages are rerunning separately with the fixed release and helper;
no timed-out command is recorded as successful. Extend only the outer
hosted comparison limit, not the actual evidence and acceptance gates.

The independent remaining exact optimized fifth public replay passed all
27/27 stages, exit 0, in 189 seconds (fixed report SHA-256
`59fa46c6e7d1a065aa59416dcd8cc59c61f50ce56bf2564de24cdc7914acbdcc`).
The verified candidate was fast-forwarded without force from
`3da816c0241d171aa2363a84689b41e66c67c53b02dadd2b0774f81a85ea9986`
to main `dec3952b87329165a1797f43305807dd8c510a98feb404c8ff00ad348aae3eb3`
with exact readback. [CI #220](https://github.com/mkusaka/renovo/actions/runs/52991665526),
[Reference #81](https://github.com/mkusaka/renovo/actions/runs/52991665845)
and [native preview #77](https://github.com/mkusaka/renovo/actions/runs/52991665671)
are new observed workflows; their terminal results remain separate from
candidate #219/local reference evidence. Continue the sixth and later
engineering waves; no overall completion claim.

The sixth optimized binary and same-source helpers were path-remapped,
packaged and independently verified. All 21 baseline preview inputs,
self-host, peer matrix and real interrupted replacement recovery passed.
The exact source-only guard memo pre/post pair was prepared with the
same flags for a separate quiet application benchmark; build time is
not application performance. See [acceptance](acceptance.md).

The sixth optimized fixed-reference gates and its matching-helper public
replay 27/27 passed. The exact same-source guard memo measured all five
positive workloads faster while preserving exact reports and six denials;
peak RSS equal. The wider historical internal large four-child benchmark
has a first-batch-concentrated aggregate regression signal and remains
under focused repeat, not an accepted general performance improvement.
New main native #77 ARM64 actually failed on an unsupported Pip branch
negative test's stdin BrokenPipe race; x86-64 and main CI passed. A
narrow test-only correction is being selected/verified before the next
candidate; the earlier red is not erased. See [acceptance](acceptance.md)
and [performance raw evidence](benchmark.md).

Two isolated portability repairs were fast-forwarded separately to
main `0a020ec5bb201265262bb28759f61500bd8ae41b08fc204e35bb42b8b5a9f604`
at 15:59 UTC. Exact official targeted Pip 4/4 and Clippy passed.
Fixed-source Maven POM 200/404/403 and all 54/104 comparisons passed,
as did the shared source-gate controls; actual new hosted native ARM64
and Reference reruns still pending. The sixth core tree remains a
separate locally validated candidate. See
[portability repair](reference-portability.md).

The sixth exact package was also exercised against the fifth in five
complete recovery cycles (240 fresh + ten overlap runs; all exact).
The focused historical large-four rerun did not reproduce the severe
original aggregate magnitude (throughput -5.99%, CPU +2.27%, p95
+17.12%); residual variation, order sensitivity and general performance
acceptance remain open. See [recovery](recovery.md) and
[benchmark evidence](benchmark.md).

Independently verified the next Elm/Unity identity and typed proposal slice.
A dedicated new official target was necessary after the shared
cross-checkout artifact cache was observed linking an older ordinary
binary despite new test-source compilation. The exact fresh production
source, CLI SHA-256 `c258a85f4aec678a9ea3b9fd407883285e10c9a22cdcd3cc3829460545f88707`,
passed all 654 selected tests with 16 environment skips and focused
all-feature Clippy. Actual pinned Elm source nine schemas/14 lookups
and native 28 decisions, three exact application-graph proposals
(12 holds, ten actual source artifact comparisons), Unity eight
native-source lookup decisions/six native paired previews with 13
negative controls all passed. Each reviewed proposal remains explicitly
non-executable. The single corrected Elm provider-matrix identity is the
only changed preview baseline: the entire normalized plan and the other
20 of 21 preview cases matched exactly. See
[Elm reviewed scope](elm-manifest.md) and [Unity editor review](unity-editor.md).
This slice is ready to enter its independent candidate CI; no hosted
or full upstream parity claim.

Repair main 0a020ec5 subsequently completed CI #221, both native
architectures #78 and Reference #82, with the actual Maven 54+3/104
and formerly failed ARM64 case green. The sixth continuation
candidate #222 completed official Nextest 1712/1712 (34 environment
skips), Python 848/848 and actual x64 native recovery, and normally
fast-forwarded to main ba91267d with exact readback at 16:11 UTC.
See [direct repair confirmation](reference-portability.md). No prior
actual red is waived; the new main workflows are independently tracked.

The next original-configuration finite policy projection is an
independent candidate. The mixed/non-major and raw caret pin/replace
scopes have separately preserved registry target, installed current,
manifest text and source observations. The verified new separate
major/non-major branch buckets preserve source branch identity,
singleton display behavior and independent trusted merge/operation
holds. Fresh C Ohm targeted 588/588 (13 environment skips), targeted
Clippy, fixed actual major 10 scenarios/16 members/16 branches,
separate scopes 32 members/24 branches, the 2-member named-group
control, 6 negative and 2 intentional collision/punctuation holds,
all exact supported output. Existing patch, non-major and raw
stages also passed (29 raw stages, 53 candidate checks, 20 negatives).
The production composite files and reference scripts were byte-identical
after independent integration. Additional most-recent timestamp
and maintenance source evidence is source-only, not a native
implementation, artifact, full config, registry or execution grant.

The next independent artifact slice preserves the exact E Swift/Go
production review sources after integration. Fresh official 60/60
focused tests and Clippy passed on its separately fixed native CLI
`cc1406a608cabece2ea767537626ac31bf7552c8ba02ad9e032021234feab475`.
Actual Swift source nine pin cases (four exact byte previews, five
holds), 20 actual constraint comparisons and separate bounded source
behavior are preserved; SwiftPM and actual branch execution remain held.
The fixed Go SDK 1.27.5 generated all four approved exact local
branch pairs; fresh locked restores/retries, one unchanged sum case,
withdrawals and generic stage/restore holds passed. The named existing
Go Reference gate now explicitly replays the local branch cases;
Swift source/native and separate Conan source-only evidence are added
to fixed reference comparison. External write authority and broad
resolver/registry semantics remain open.

All three hosted workflows on exact sixth main `ba91267d` passed
(CI #223, native candidates #79 on x86_64 and AArch64, Reference #83
including comparison, verify, coverage and fuzz). The independent
Elm/Unity candidate #224 subsequently passed all 1720 selected official
tests (34 environment skips), Python 848/848 and native interrupted
recovery; main fast-forwarded normally to `4b6523b8` with exact readback
at 16:28 UTC. Its independent main workflows remain tracked. See
[actual receipts](recovery.md).

An independent Maven reviewed metadata slice passed a fresh official
632/632 selected tests (16 environment skips), focused Clippy and
actual fixed Maven lookup/POM metadata observations (17 profiles,
35 release rows) plus exact native reviewed decisions (17 profiles,
7 eligible rows and 13 negative controls). Existing Maven/Gradle age
30 candidate/40 decoder and Gradle 18-profile/52-row source-native
comparisons passed. The new read-only exact Central-coordinate receipt
binds the original single-POM identity, explicit observation time,
resource digests and the complete response roster; no network or
publication authority. See [Maven review](maven-review.md). The
production implementation, source oracle and tests remained
byte-identical in the subsequent integration. Hosted gate pending.

The next independent verified-artifact slice preserves the E source
and exact local-only authority separation. A fresh dedicated official
target compiled the three proposal/branch families and passed 96/96
selected tests with focused Clippy, then froze native binary SHA-256
`2968e22a0936a0ad300fa217eef41add7da6cf8eff2d5341505b5be3cd3cd8cc`.
The fixed .NET SDK 10.0.405 verified four reviewed NuGet leaf stage
observations and restored observations, four new graph-preserving
local candidate branch pairs with independent frozen restores, retry
and withdrawal, and a changed-topology hold. Fixed Go 1.27.5 verified
four receipt-bound stage observations and local restores, including
the unchanged historical sum case, with generic authority held.
No remote stage, generic restore or wider solver grant is introduced.
The existing named independent SDK gates are extended to cover the
new modes; this integrated candidate's hosted checks remain separate.
See [reviewed local stage](reviewed-local-stage.md),
[Go reviewed scope](go-leaf-local-branch.md) and
[NuGet graph branches](nuget-graph-local-branch.md).

Exact original-policy composite candidate #225 subsequently passed
1731/1731 selected official Rust tests (34 environment skips),
Python 850/850 and actual interrupted native recovery; normal main
fast-forward to `0257e661` was read back at 16:37 UTC. Prior Elm
main CI and both native architectures passed; Reference verify and
coverage and the Maven 54+3/104 stage passed, but its remaining
comparison and fuzz jobs were cancelled by the next main update.
They are not recorded as successes or regressions.

The next independent maintenance policy mode uses the same exact
original ReviewBasis and real Yarn/pnpm lock graph, but no fake
dependency or ordinary update group. Fresh dedicated Ohm selected
596/596 (13 environment skips), focused Clippy, 22 actual source/native
schedule comparisons, two trusted policy controls and 22 negative
controls passed; the previous patch, non-major, major, separate and
raw pin-stage comparisons remained exact. The native immutable binary
SHA-256 is `0ae0daaa63cde98f7672a50947a432b69fa79fad1e1f7a81e3ae6bfbef790373`.
The actual fixed two-original plus synthetic source also verified
15 profiles and 143 schedule observations. Manager enforcement and
artifact execution remain unknown/false. See
[maintenance intent](best-practices-maintenance-branch.md).
The separate replacement source-only proof of absence/applicability
uses 20 current metadata observations, nine synthetic controls and
35 mocked lookup calls; it does not claim broader registry, target
metadata or native replacement execution. See
[replacement source boundary](best-practices-replacement-scope.md).

The independent Hex slice passed a fresh selected official regression
suite and focused Clippy, fixed actual source 28 profiles/26
declarations/30 transformations, 32 exact native comparisons and
16 exact byte edits (20 deliberate scope holds, two empty wrong-scope
extractions). The older fixed ecosystem reference remained 21/42
exact. Both previous/new preview sets passed 21/21; the corrected Mix
fixture changes its input digest only, no normalized report output,
and all other 20 entries are identical. Tested immutable binary
SHA-256 `29b4346bb353fc1d3774dc94f145e3169841ee2743bcae3bf9bc28311d7ece9c`.
See [Hex review](hex-literal-reference.md). Related Julia source-only
identity/General metadata/compat evidence has seven declarations,
six datasource profiles and 13 lookup profiles/16 transformations,
all exact against the pinned actual source. No Julia native scope
is claimed yet. See [Julia source boundary](julia-identity-reference.md).

The next independent artifact stage extends only explicitly sealed
local scopes: fresh E official 85/85 selected tests, focused Clippy
and immutable native SHA-256
`54e05d2570848e496b8bcecd233ff47ec64134933fd1e955cbb6d3744f74f7bb`.
The actual fixed .NET 10.0.405 graph source independently generated
nine lock/frozen comparisons; four admitted native graph local
branches, reviewed stage observations, explicit recoveries, restored
observations and retries all matched, with changed-topology and
receipt-less generic operations held. Actual official Terraform 1.17.3
inert provider mirror generated seven independent lock/repeat controls,
three admitted exact local branch pairs and locked/retry/withdraw
controls; incomplete platform and generic authority held. All explicit
SDK reference flags now replay these verified local cases. No remote
stage, arbitrary Terraform provider execution, or broad resolver
claim. See [NuGet graph](nuget-graph-local-branch.md) and
[Terraform local mirror](terraform-mirror-local-branch.md).

The next independent native replacement projection uses the same
exact original ReviewBasis and complete verified literal rule catalog.
Fresh C Ohm selected 598/598 (13 environment skips), focused Clippy,
20 actual current/source observations, nine actual fixed source
shapes, ten supported native literal replacement proposals, one
explicit alias-graph hold and 22 negatives all matched. Existing
patch/non-major/major/separate/raw and maintenance comparisons
remained exact. Tested immutable binary SHA-256
`7c335b34baf21785df08c8e0d469bc0e5264dcd16ef6d88ae4c31a8ef958ae0a`.
Existing destination, co-target, ordinary coexistence, source/lock
unknown and unsupported alias boundaries remain visible; no ordinary
replacement execution, registry target observation or publication
authority is inferred. The fixed reference gate now replays the same
source comparisons and additionally the native checks, without
duplicating the source capture. See
[replacement scope](best-practices-replacement-scope.md).

The next independent exact Julia General review passed fresh official
664/664 selected tests (16 environment skips), focused Clippy and
fixed actual source/native 15 profiles/34 release rows, 11 exact
manifest previews, five intentional incomplete profiles and 24
negative controls. Immutable final debug CLI SHA-256
`398e1dcca0403f1e5be301cf721066a65733653913ca5c3f025d694bb5cd0326`.
The source-only original identity 7/6/13/16, previous exact Hex
comparisons and all 21 fixed preview observations passed unchanged.
The separate read-only operation requires the same exact package UUID
in the project and independently supplied General info plus versions
responses, and models current-dependent deprecated releases, freshness,
explicit minimum release age and exact literal replacement. Ordinary
default lock/workspace/alternate-owner holds are independently tested.
No Pkg execution or full Julia/legacy route parity is claimed. See
[reviewed Julia boundary](julia-identity-reference.md).

Separate verification/evidence candidate: genuine fixed upstream
and Renovo optimized grouping-projection workers ran both small and
dense fixtures in four alternating unsampled pairs plus two alternating
separate memory-sampling pairs per workload, with exact normalized
output and all resident budget gates. The actual measured warm small
p50 47.063/0.185 ms and dense p50 1913.869/1.261 ms (upstream/native)
are strictly restricted worker request ratios, **not equal internal
work or all-Renovate runtime improvements**. The actual original does
more branch configuration/metadata and is supplied candidate updates;
the native computes finite candidates and does not return that full
metadata. OS cache temperature, JIT/AOT, input reuse, child invocation,
IPC/serialization, external I/O exclusions, each sampling unit and the
exact compared output projection are audited explicitly in
[benchmark evidence](benchmark.md). Raw four gzip members preserve
complete original report and checkpoint bytes; cold comparable public
npm operator input preflight completed, actual pair measurement remains
pending. The independent Go portable roster, Swift raw spans and
reviewed-stage pair abstract models extend the dual-version Z3 suite to
25 models (344 unsat proofs / 190 sat controls). Four additional direct
Kani condition proofs (bucket, raw floor, branch membership and
maintenance) passed with exact integrated source SHA; uncompleted
symbolic raw lookup/selection and generalized properties remain held.
See [verification ledger](../verification/README.md).

The next independent verified artifacts extend explicit local-only
receipt operations without granting generic publication. E fresh
official 100/100 selected tests, all-feature focused Clippy, exact
immutable CLI SHA-256
`e1900ef4a1c74af7a0d43e1b3a69aea6db665542bf2b9b52b76862859ddbb7a3`.
The legacy Pip exact source four declarations/six inert artifacts,
one local candidate, two receipt-bound stage observations, exact
restore/retry and generic holds passed. The new closed multi-platform
hash-set receipt generated two exact local branches in SHA-1/SHA-256
repositories, retry/withdraw/receipt-less holds; actual fixed Pip
26.3 verified six offline downloads including three from the actual
committed candidate and two hash rejection controls. The fixed
Terraform 1.17.3 mirror replay verified seven independent/frozen
controls, three exact local branches, three typed stage/restore
operations, restored observations/retry and generic holds. Existing
SDK flags and pinned source comparisons replay these actual modes;
Pip-only branch flag is isolated from the independent uv check.
See [Pip hash-set](pip-hash-set-local-branch.md), [legacy boundary](pip-hashed-local-boundary-audit.md) and [Terraform](terraform-mirror-local-branch.md).
The exact modified Python wrapper ran successfully with the same
immutable E binary and checksum-verified official Pip/uv tool wheels:
Pip explicit branch2/committed candidate offline downloads3 of six,
hash rejection2; independent uv 0.13.15 stale `--locked` hold and
both exact old/new wheel sets, native plan/ordinary write and hidden
branch/stage/restore holds and withdrawal all matched. The Pip-only
flag did not pass to the uv oracle. No actual project install/build
or remote registry access occurred.

Independent actual original Pi Action candidate stage: fresh private
Ohm 599/599 selected (13 environment skips), focused Clippy, exact
fixed 11 source scenarios / 63 lookup proposals / 28 resulting
branches / 45 final members, one trusted downgrade and 19 negative
or partial controls. Native immutable binary SHA-256
`25b7c03b58aff8e388c20cb57401784770f2a8a8a79011873983e75313565657`.
The original three exact SHA/tag pins, raw config and workflow
bind to the same ReviewBasis. It distinguishes ordinary candidate
priority and same-tag digest eligibility, then removes pending
members after selection without inappropriate fallback, retaining
source group/singleton branch identity. Earlier ordinary/raw/
maintenance/replacement source-native checks still all match. The
fixed oracle uses synthetic release observations and claims no
actual target availability, provider action or publication authority.
See [Pi Action scope](pi-action-candidate-scope.md).

Independent Hackage/PVP finite review: fresh official Nextest
662/662 selected (16 environment skips), focused all-feature Clippy,
exact immutable CLI SHA-256
`cd73ec152097c967f4168dc8ea2dcb38e81d6a0afc8c86b0c3dcf2fa46b77f41`.
Fixed actual Cabal source 30 profiles/32 declarations/21 updates and
eight ordering controls; native 18 finite profiles/75 release rows,
15 exact widened constraint and manifest previews, 12 intentional
scope holds, 23 negatives and three age/freshness controls all matched.
All 21 previous exact preview observations still match. The reviewed
PVP comparator uses whole dotted integer arrays and two-component
major rather than padded semver or floating aliases; Hackage
unpreferred remains distinct from deprecated. Ordinary Cabal/Stack
possible project/freeze ownership is conservatively protected. The
old exact literal legacy path is not full pinned source compatibility;
no actual Haskell solver, registry access or authority is claimed.
See [PVP scope](pvp-cabal-reference.md).

Independent original metadata review: fresh exact Ohm Nextest 601/601
selected (13 environment skips), focused all-feature Clippy and fixed
source/native 240 raw metadata decisions, 34 general timestamp/ordering
controls and 19 negative/identity controls, all matched. Immutable CLI
SHA-256 `f63ff1bcc67b6d28a9b99ef36560995260788be426b6d8bc719930e130deda3a`.
The restart after a shared executor interruption rebuilt the same fixed
source and completed all checks; the interrupted earlier compile alone
is not counted. Raw ordered release observations stay distinct from
later candidate filtering, preserve duplicate order and invalid-label
timestamps, and hold missing, ambiguous and unsupported evidence. All
prior composite/read-only scopes replayed unchanged. Synthetic release
histories do not establish actual registry completeness, abandonment
or artifact/publication authority. See [metadata stage](original-metadata-stage-source.md).

Independent reviewed Gradle catalog and verification-metadata pair: official
Nextest107/107, focused Clippy and actual pinned source/inert eight-artifact
fixture matched. Immutable debug SHA-256
`437e69fb0f9f286c29184f2aa457d35cac780ffa6e20c832f6d23e1e6f104669`.
Two SHA1/SHA256 local candidates received exact typed stage observations,
were withdrawn and restored by their original sealed pair, and were
rechecked at the same commit; wrong receipt/ref/mode/hidden artifact
controls held, generic remote stage and restore still held. No Gradle
solver, wrapper or remote publication is inferred.

Repaired-chain exact integrated checkpoint (local tree
`4396971fff4243b3059754b7dc778d39186fc106a16324097b8530d360d1e05c`,
source `16c9d1662c4065e3a2e34d0ce95cb6f1e0bab9c0b96a8d92491c511a3f9ea239`,
remote candidate commit `155e939321bbbeb29212857e8796b2b74b95cad95493485b73218bf3cc3451dc`):
full official Nextest **1785/1785** with 34 skips, complete all-target
all-feature Clippy with warnings denied, Python **867/867**, formatting
and clean source. Immutable exact debug executable SHA-256
`affd982e10053b9dc321625659e3a0d199162188d385c1d6a18f83e10d175b52`.
The first attempt exhausted the workspace's disposable build storage during
link; the complete successful retry was in a fresh isolated tmpfs target,
with no source/test weakening and no other agent's build cache modified.
This later local combined candidate does not replace the independently
tracked exact published main CI/Reference/native-candidate statuses.

Actual repaired main `0574f981…` Reference #91 completed green on
31 December 2026 at 17:29 UTC, including the corrected Elm local-vs-registry
name matcher and all 27 public replay stages. Its normal CI and separate
scheduler-change candidate #246 also passed. The long-running workflow
policy then advanced main to `ab47be8e…` by checked fast-forward. The new
main's own runs and measured pre/post waiting and execution evidence remain
separate; no runner concurrency, permissions or billing settings changed.

Standalone Yarn deduplicate 6.0.2 (five exactly pinned official archives,
99 allowed archive files, actual isolated Node CLI, no tool lifecycle or
registry access): five admitted inert lock fixture transformations matched
native and independent tool bytes and graph semantics and repeated as exact
no-ops. Two broader tool-accepted cases remain deliberately held by native.
This is actual tool comparison, not general Yarn install/solver or remote
publication. See [standalone tool record](yarn-deduplicate-tool-reference.md).

Independent explicit ordinary release metadata extension: fresh Ohm
Nextest604/604 selected (13 environment skips), Clippy and the fixed
source/native comparison matched 19 original identities × 13 profiles =
247, 428 admitted labels, 35 actual-lock/source-current conflicts
held, one admitted prerelease outside ordinary stable scope held, 87
selected ordinary rows, 28 negative/freshness/identity controls and six
old-mode exact-byte controls. Immutable CLI SHA-256
`2329892407db3eae8bff2cff6ede90cb8613e12b551e9d712a9594fa51849747`.
Source catalog explicitly binds ordered latest/deprecation/stability/current
presence metadata instead of assuming all supplied labels prefiltered; raw
current drift cannot silently replace the verified installed lock. Previous
scopes and their older input/hash contract also re-compared unchanged.
The separate raw abandonment observation does not imply its response is
the same unless an independently bound identity proves it. Synthetic source
responses grant no registry, artifact or execution authority. See
[explicit source metadata](ordinary-release-metadata-source.md).

Independent finite Conan registry/identity review: official targeted
Nextest616/616 (13 skips) and all-feature focused Clippy passed. Exact fixed
source nine profiles / 28 returned release rows / 12 literal previews, plus
original seven extractor and 13 route/digest/cache cases, and native 37
negative plus three freshness/age controls matched. Immutable debug SHA-256
`71bcfd6a31a4e630f19d6190abfc7f572363ce76ed47f26b22fc402975b362ca`.
Actual source missing-current `invalid-value` and 500/501 major increment
boundary were retained. Short local identity, full old recipe/channel and
literal user-only suffix remain distinct; no wrong recipe can borrow an
approved channel. Strict canonical Conan Center YAML and private exact
same-name channel responses are supplied-data preview scopes only. No live
registry, revision edit, package execution, Conan solver or ordinary lock
bypass. See [Conan scope](conan-identity-reference.md).

The immutable combined debug checkpoint `affd982e…` independently reran the
new reference paths: original raw metadata 240 + 34 + 19 with zero difference;
legacy Pip four declarations/six inert payloads, exact stage2/recovery1; Pip
26.3 hash-set two exact SHA1/SHA256 branches with two reviewed stage/recovery
operations and retries, six offline downloads (three candidate downloads),
two invalid hash denials, no package install/worker/external index; pnpm
11.29.1 five shared local candidates (3 four-file and 2 two-file), all five
exact stage, withdrawn hold, restore, stage-again, same-commit retry and
committed frozen replay. Generic stage/restore remain held. This validates
the combined production wrapper rather than only the independent features.

Fixed Yarn Classic 1.22.22 actual frozen comparison separately completed
12 fixture executions: old and deduplicated forms for all five admitted
inert lock fixtures, plus missing-mirror and mismatched-hash holds. Every
successful original/candidate manifest/lock/mirror byte sequence stayed
unchanged and installed inert copy identities/edges matched. The initial
Node permission-model `process.binding` denial is recorded separately;
actual successful execution used verified stronger kernel network,
filesystem, PID and capability isolation, no credentials/lifecycle scripts,
and exact official tool archives. Only the closed standalone transform and
frozen witness are established; no general solver or remote authority.
See [Yarn Classic record](yarn-classic-frozen-reference.md).

Independent typed local Yarn dedupe: fresh official Nextest647/647
(13 skips), all-feature focused Clippy, exact immutable CLI SHA-256
`b33a2aa1511898885cfeabc5bf66af8ebbabda7c45bdefae1d5d15bf251186dc`.
Fixed official Yarn Classic 1.22.22 actual 16/16 isolated frozen checks
(10 original/dedup, four independently reviewed committed candidates, two
negative mirror/hash controls). Four typed local stage/withdraw/recovery
checks with exact commit and preserved HEAD/index/worktree, generic
lock-only stage/restore held, existing paired Yarn/general artifact
fixtures retained. The exact Yarn archive digest is in the caller-attested
frozen receipt; it is not proof of process invocation. Standalone actual
deduplicate 6.0.2 retained five exact byte/semantic/repeat results and two
native holds. Python3.12/3.13 each20/20. The optional fixed Yarn reference
replay requires all three trusted local archive/tool paths and kernel
isolation, not a live network fallback. It is local reviewed artifact
behavior, not general resolver/remote publication.


Independent original Pi packageManager review is now source/native checked
against the pinned source in 19 finite scenarios: 28 proposals, 19 distinct
observations and 28 negative/freshness/identity controls have zero
differences. Exact Ohm Nextest605/605 (13 skips), Clippy and pure standalone
1/1; immutable binary SHA-256
`dcd87ad9ce92a5e18cbe8fe883831ac98bc011c1fe4d6004355aea57c4621671`.
The original pnpm 12.26.0 tool graph (17 packages/snapshots, 16 optional
platforms) and separate application graph are bound to exact old bytes.
The source update-lockfile strategy may emit an exact literal value while
isLockfileUpdate is false. Review previews the manifest candidate only:
there is no target runtime or tool/archive/graph verification, provider
execution, artifact or remote approval. Dedicated source/native comparison
is in the public reference lane; the separate full lifecycle acceptance
remains open.


Canonical same-operator npm literal range batch acceleration is verified on
an isolated exact source tree: official Nextest642/642 (13 skips), whole
workspace/all-target/all-feature Clippy and optimized release using the
same official flags. Every extract/plan/patch raw output SHA matches
before/after and the prior pinned-source normalized result, across 30
balanced fresh pairs (32/128/512 dependencies). At synthetic512,
native cold task p50 626.458→34.020 ms; plan305.282→11.612 ms,
patch299.803→7.511 ms, CPU5.0246→0.1816 seconds for eight tasks.
This isolates the previously sequential ^/~ full-manifest scans;
it is not whole-Renovate performance or a universal memory reduction.
The production change admits only the existing canonical exact/caret/tilde
same-operator span/identity scope, preserves guarded fallback, and maintains
all artifact/authorization checks. See [benchmark](benchmark.md) for
raw pinned output equivalence, sampling limits and build identities.
Unregistered independent algebraic SMT model has dual local 10/9 results,
but the older CI solver remains an open compatibility check.


Independent Rust toolchain channel source/native scope: official isolated
598/598 selected Nextest +13 documented skips, Clippy warnings denied,
fixed source24/11/25/18, native20/25 exact manifest previews, four extraction
holds, two host-specific holds, 27 negative plus five age/freshness/order
controls, zero source/native comparison differences. Actual malformed
short-nightly date fallback found and fixed before full rerun. Immutable
binary SHA-256
`860d717949eb2730068dfc829fef6f8b5b44dbcf2f741bef2cc371d2a0bbaab7`.
The separate review binds exact supplied manifests.txt and channel bytes,
not live official transport, runtime install, rustup execution, Cargo
resolution or publication. Narrow capability ledger and mandatory pinned
reference replay now reflect that boundary.


Source-only complete supplied corpus joint branch comparison now establishes
the exact seven fixed public input files, not the entire live repositories:
30 actual extracted declarations (17 ESLint +13 Pi), 28 lookup-eligible
and two explicitly skipped workflow rows (ubuntu latest invalid-version,
setup-node node-version-file unspecified-version). Five scenarios/profile,
120 unique mocked datasource calls (same package response reused by direct
and peer siblings), 221 flattened updates, 103 combined branches, 195
members, 77 in-memory manifest-changing branches and 10 maintenance
proposals. No isolated-vs-joint differences or cross-lane branch-name
collisions in this finite matrix after maintenance dedup. Current-only
case still produces 14 raw dev-caret pins across three branches; actual
merge/recovery, complete registry history, tool/runtime and lock graph
generation, entire repository extraction and native combined eligibility
remain open. See [whole fixed source lifecycle](original-full-lifecycle-source.md).

The EKS addon source-only boundary has 30 fixed filter/response profiles,
24 mocked SDK calls (no client/credentials/network), 20 actual lookup
cases/26 source candidates, 16 versioning controls and three independent
fixture/mutation tests. The exact source can include foreign/multi-addon,
unconfirmed requested cluster, any-cluster defaults and ignored pagination;
the future native scoped reviewer must not infer completeness from these
labels. This is not yet native behavioral coverage; [source boundary](eks-addon-scope.md) remains read-only evidence. Both source comparators
are now wired into the pinned reference lane.

Optimized canonical npm batch at synthetic512: the three non-editing
auto_locked/auto_both/bump_locked modes independently replayed exact
pinned source/native output and unchanged manifest with all512 declarations;
the bump_both 512-change mode retains previous exact pre/post evidence.
No timing was inferred from these additional correctness-only runs.


Original peer/engine and opt-in full pinned workflow extraction inventory
independently verified in one exact native tree: Ohm606/606 +13 documented
skips, Clippy pass, immutable SHA-256
`92d47e06d6543bf9b1b3ba7591749c9a5a6df09315a3ca6f9428d0b3cbc38a6f`.
Peer/engine 43 source lookup rows, 50 filtered candidates, five Node
engine previews, five invalid skips, 33 negative/identity controls and
26 distinct observations, zero differences. Workflow actual five
extraction rows (three Action pins plus two explicit skips), 22 opt-in
skip comparisons, 22 legacy byte-identical controls (explicit false
and default, and independent old binary), three negatives, no differences.
Current scope is exact fixed corpus, not all repo workflows or target
runtime/archive/lock, artifact or execution authority. Dedicated native
comparators retain the prior default Action response and same source
membership, and the opt-in inventory is a distinct identity.


Independent Helm/uv read-only scopes now native/source checked together:
official625/625 Nextest (16 environment skips), Clippy pass, immutable
SHA-256 `5a142efe01aeb91f274d5ee488b2be15f8c9a1ccd452a089afd9a26293252319`.
Helm3.19.0 fixed official archive and kernel-isolated file-only local
update/build twice, two exact frozen lock/archive repeats, stale digest
hold. HTTPS canonical digest accepted up to the expected missing-repository
error; stale rejected earlier, no successful HTTPS solver, remote
registry or cluster operations. Native one consistent digest, stale and
local authority holds. Optional exact Helm reference gate requires both
trusted local archive/Node inputs and kernel isolation.
UV0.13.15 exact relative external mirror captures old/new two rows and
three supplied wheel receipts per candidate, two exact locked repeats and
stale hold, native two exact reports plus three negatives. UV lock hash
binding, portability, source and artifact verification remain explicitly
false; no install/build/registry. Python3.12/3.13 each Helm9 +UV3 static
tests pass. Existing fixed wheel reference wrapper now also checks exact
UV leaf capture and native inspector with the verified executable hash.
Both narrow lock evidence rows remain separate from general solver
coverage and local/remote write authority.


Latest exact combined source (through Yarn typed recovery, original PM,
npm same-prefix batch, Rust channel, peer/engine and Action inventory,
Helm/UV and EKS review) independently compiled in a brand-new official
isolated target: Nextest1824/1824 across197 binaries (34 documented skips),
Clippy all workspace/all targets/all features warnings denied, Python896/896.
Exact tested tree44ae12f7fc8e39bacf1096f3ce242f670369d7eb2ca28d8e00fcf0ef2dcc7cd0;
immutable executable SHA256
`0ee421809d17295d7e50872cd7c84e37b3601fc5493034f6c53a36c05bb018b0`.
EKS actual pinned source30/20/26, native strict8/13/28+6 hold, zero
differences. The separate source-derived scoped labels grant no AWS
client, identity/cluster runtime, custom file, install or artifact authority.
This is full local code/test gate of the exact combined candidate,
not a promotion of the 18 broader acceptance criteria, hosted latest
Reference/full architecture package and actual production readiness.


Exact combined executable 0ee42180… independently rechecked the same
pinned actual source capture (hash-verified plus expected fixture
validators) after integration: PM19/28/28, peer/engine43/50/5/5/33,
workflow11/22 skip rows/22 legacy bytes/3 negatives, all source/native
difference0. On that same immutable binary, fixed Helm file/digest,
full private HTTPS actual solver, UV, Yarn standalone and Classic frozen
reviewed candidates all repeated successfully. The Helm unprivileged
18443 fixture has four actual exact update/build archive sets; stale
digest rejects before network, missing target Helm rejects, and wrong
hash/version Helm itself returns success but independent exact receipt
comparison rejects them. Native still holds explicit-port authority;
no actual external registry/cluster and no broader artifact/write grant.
Exact local wheel executable hash matches the verified official wheel
member. See [combined regression record](recovery-evidence/current-combined-reference-regressions.json).

The whole original source branch priority follow-up retains all 103
actual joint branches and independently distinguishes 19 source
same-declaration first-key collision drops (seven ESLint pin before
ordinary, twelve Pi ordinary Action before digest) and seven pending
prunes; ordinary npm alone166 flattened/68 branches/153 retained, seven
collision and six pending drops. These exact finite source observations
are not a completed combined native branch planner. Go module directive
source-only now independently validated20/23/20/16/16 and explicitly
records two unsafe source hypothetical major rewrites, CRLF normalization,
and separate floor/toolchain constraints; no automatic floor edit
authority. Both actual source comparisons remain mandatory pinned checks.

Formal extensions: fixed local dual complete Z3 4.8.12/5.5.0 actual
27 models370 unsat/209 sat, including the previously unregistered npm
batch algebraic model now verified in the older version and registered.
Verus exact combined20/0, only from actual result. Two new direct Kani
PM/peer conditions0/5 and0/381 (six unreachable) passed, with bounded
current-selection and other timed-out/unexecuted source predicates
still explicitly not proven. Host exact latest D/Reference gates remain
independent. Broad same-source four-plan native pre/post guard retained
all four exact input/report SHA and 48 plans per build: aggregate
throughput+2.89%, CPU−7.41%, p50+0.82%; one mixed-colocated CPU+4.48%
and adverse tail sample remain recorded, no universal improvement
claim. Separate sampled observed memory and timing limitations in
[benchmark evidence](benchmark.md).


Independent whole-original explicit source-catalog raw stage now actual
verified: all14 original canonical caret declarations over both profiles
and five finite joint scenarios each: 70 native raw rows, 70 source pin
proposals, 61 final ordinary candidates, 137 source-admitted releases,
zero current-vs-installed drift in this joint matrix and zero differences.
The older29 explicit current controls retain seven actual raw-current
conflicts, 20 negative/identity controls, four legacy exact default
byte controls. Ohm606/606 +13 documented skips, Clippy exact, immutable
SHA256 `9ce02df4b42bd4d57bec5b863123425a9a0ee946fb4f0152b1350a96e169cea2`.
Old default raw29/7/53/35/20 and explicit ordinary247/428/35+1/87/28
+six legacy-byte controls separately reran; no unsafe installed-lock
authority or admitted prerelease expansion. The read-only opt-in
catalog shares validated exact metadata/current but intentionally
reviews raw pin/current conflicts as separate from installed ordinary
selection. The dedicated new raw comparator also invokes the actual
full original joint source capture, including source branch priority
and all preview digest validation, so the same full source capture
is not redundantly repeated in the reference lane. Old raw standalone
negative and stage checks remain separate. Actual combined native
branch membership, in-memory raw literal edits, target graph and
provider/worker/SCM authority remain separate.


Independent receipt-bound exact Helm HTTPS lock pair (including explicit
nondefault-port authority in the separate pair mode) verified official
579/579 +13 documented skips, Clippy and exact linked source, fixed
archive/tool actual private TLS mirror repeat. Immutable binary SHA-256
`68b9371fc053e31bfe96346820d5a447038af9249941a4b0cd2732d8febf722e`.
Actual update/build2+2, four exact archive sets, 14 fixture-local TLS
requests, stale zero network, three independently held missing/wrong
hash/wrong version cases. New pair inspector matched exact receipt1,
held wrong-hash/version substitution2, stale/missing2; previous strict
no-port inspector holds explicit-port2 and maintains local/digest
boundaries. Old/new chart/lock row digests, exact declared repository,
index/receipt archive URL/name/version/size/hash bytes and non-target
spans bound; supplied metadata/tool invocation authenticity, source
authority, artifact verification and publication remain explicitly
false or separate attestation. The same optional fixed isolated Helm
runtime reference now exercises both inspectors, without a duplicate
solver invocation or live fallback.

### 2026-12-31 20:32 UTC: exact repair and acceptance closure evidence

- Repaired main `f1915417f77654681cc651ac5e33bb8f337c2c7b678eb1f18a6d7ba7a81329b9`
  actually completed CI287 (including SCM), native103 both architectures,
  and Reference111 all four required jobs. The actual public result
  was 27/27 with zero failures, including both formerly failing branch
  object formats. No intermediate broken main was created for the repair.
- Subsequent separately green branch gates were normal fast-forwarded:
  `52d84a86` at 20:25:01.753 UTC, `9b0f5e0b` at 20:25:05.156,
  `6388b96c` at 20:31:34.410 and `7cb8bf46` at 20:31:38.515.
  Each new exact main's long jobs remain independent; branch results
  are not substituted for them. Intermediate coalesced jobs are not passes.
- AC05/07/11: fixed actual complete trees 50 extracted declarations,
  41 eligible, nine source skips, 17 manager matches; independent native
  extraction 657/657 +13 skips, Clippy, source/native zero diffs and ten
  controls. Actual pinned source branch witness six scenarios / 202
  flattened /79 branches /168 retained /26 collision /8 pending drops.
  Candidate integration is in progress, not yet a complete lifecycle.
  Actual source literal artifacts: 158 changed steps, nine held
  maintenance steps, one real Docker source failure; 89 file changes.
  Custom regex source replacement left old download/execution text;
  the result is not executable authorization.
- AC08/09: actual fixed Cargo bare default-caret lock-only lifecycle
  with independent old/current/new graph; subsequent generic converse
  guard retained six normal stage and recovery cases and denied all 14
  unsafe or ownerless cases across SHA-1 and SHA-256. Independent
  670/670 +14 skips and Clippy. Actual fixed official Bun1.5.0 isolated
  pair and maintenance both text v2/config1 with exact repeat and frozen
  stale behavior. Existing native default origin held explicit private
  URLs; an exact receipt-bound path is under implementation.
- AC08/11/16: [verified paired npm artifact through full synthetic
  publication recovery](publication.md#reviewed-paired-artifact-rehearsal)
  both object formats, exact local branch, stage and both remote-tree
  content strings in an isolated synthetic transport. No real writes.
  The complete original configuration-to-artifact-to-operation path is
  still open.
- AC13: exact receipt input selectors with 240 deterministic controls,
  Rust smoke6/6, three fuzz binaries checked. A pinned cargo-fuzz
  distribution was independently verified for longer instrumented
  campaigns; sanitizer results pending.
- AC16: exact integrated public shadow soak 30 passes/480 cases/600.051s,
  zero errors, FD delta0, zero remaining children, parent peak20,136KiB
  under 65,536. Coordinated shared load, not a quiet performance claim.
  See [raw evidence and scope](recovery.md#latest-integrated-read-only-public-shadow-30-paced-passes).

AC02/06/12 retain local verified status, pending exact final integration
and main replay. Other criteria remain open: no completion by count,
no relaxation of source/graph/operation parity or security boundaries.
Human-required external distribution, signing, review and actual
production operations remain excluded as requested, not performed.

At the next checkpoint, the planned sustained sanitizer build was stopped
during compilation (exit 130), with zero campaigns executed. Record AC13
sustained coverage as incomplete; no retry or delegation of that stopped
scope. Subsequent work is limited to ordinary functional compatibility,
operations, distribution evidence and performance. The earlier six
receipt compatibility smoke tests and ordinary compilation evidence
are unchanged.

The subsequent reassigned independent verification/documentation lane was
also stopped. Its remaining checks are not completed, and neither stopped
scope will be restarted or transferred. Previously recorded exact evidence
is not promoted to a current final acceptance result. The continuing lanes
are ordinary original-source functional compatibility, fixed artifact
workflow compatibility, and representative npm performance; normal
integration-gate observations remain separate.

At 20:43:22.619 UTC the exact raw-source catalog main
`9b1416058a3bae457182757117f1cf563a2f4b92b5e269f182ec915870a87f3d`
was read back after a normal ahead-two fast-forward; both distinct
candidate CI296/297 actually succeeded. To preserve individual source
commits without unnecessarily creating intermediate main workflows,
the next locally reviewed chains are queued as exact tip candidates,
ahead five (`6f59cef7`) and ahead six (`f43a143b`). No claim is made
about separate hosted success for intermediate commits.

The complete original-tree candidate native gate independently passed
all six source scenarios, 202 flattened candidates, 79 branches, 168
retained occurrences, 26 first-choice drops, eight pending drops,
12 equal repeated occurrences and 17 ordinary identity/metadata
controls, with zero source/native differences; official 657/657 plus
13 documented skips and Clippy/fmt. Source
`c8297cb7a5f7ff07da89004546c996952d1008e5400d50be5a639cd006603470`,
immutable binary `3cab2d6acfff1a9b71e08c6a038cd7fa6550cf17d29f2464da8733f7db9f2439`.
The integration connects this to the same fresh source witness; literal
artifacts remain a separate normal functional gate in progress.

Bun fixed native/source exact paired and maintenance modes subsequently
passed all 641 official focused tests (+14 documented skips), Clippy/fmt.
Exact official bundle/mirror, all old/new compressed archive receipts,
four local branches/stage/recovery checks across the two object formats,
and unchanged committed authority/runtime inputs. See
[bundled actual evidence](bun-private-typed-verified.md). This supplies
bounded real artifact compatibility, not permission to deploy or publish.

Complete original-tree literal compatibility is independently verified on
source `6d57f73aabb25bcd9b408302cfaee66412628709591b74573e19762ddb20b1a8`,
immutable native SHA-256
`cc0244eeb6a11c2bd2628816e288a1eb5f33d0ef77a7d1b26c6aa6cc243c391f`:
79 branches, 168 steps, 158 changes, 89 changed file instances, 78
completed literal sequences, nine held maintenance worker steps, one
actual source Docker literal failure, six ordinary scope controls,
zero differences. Official 660/660 plus 13 documented skips and
Clippy/fmt. Full native literal output is now integrated with the
same fresh pinned source oracle.

Each original repository's complete 20-blob tree was independently
recreated in a disposable Git object store (exact ESLint SHA1 and Pi
SHA256 root tree), including the previously unmaterialized 21 public
files. Independent acquisition matched every byte. Source commit and
local fixture base remain separate identities. Current-pin source
branches were connected to exact graph projections: ESLint separate
9/2 pin components and Pi3, all three source manifest digests match
the native projection, six projected local branch/repeat cases.
Captured original nested/marker scopes still hold the generic
committed pin route. The narrow complete-original Pi pin route is
under development; it will not remove generic workspace controls.
The ESLint postUpdateOptions dedupe requirement remains independently
held, and a synthetic Action digest is not a real registry receipt.

The first ordinary integrated all-target Nextest compile was stopped
by actual tmpfs exhaustion at link time (exit101, no tests ran), not
an assertion failure. A-owned regenerable package build outputs only
were reclaimed. The same 205 integration targets plus library are
being run in two disk-bounded batches, with exact target list and
separate lint/doc gate; no stopped independent work was resumed.

The disk-bounded ordinary test suite completed 1242/1242 and 637/637,
35 documented skips in total (205 integration targets and the library).
The exact integrated source had an item-order Clippy lint in
`release_metadata.rs`; moving the helpers before the test module changes
no function body or test. A second ordinary Clippy run advanced to a
byte-string notation lint in the previously completed receipt unit
source; the notation-only change preserves the same three byte values.
No stopped sanitizer or independent scope was restarted. Final ordinary
lint/doc remain separately pending on the corrected tip.

Candidate group `f109ca48` (run 53036902457) actually failed at its
ordinary Clippy step with the first item-order diagnostic, after fmt and
dependency review. This is a genuine branch failure, not a canceled
check and not an assertion failure. It was not put on main. The
subsequent corrected tip retains all prior commits and will require its
own complete candidate CI before normal fast-forward.

At 21:07:41.160 UTC exact provider/Cargo group `44d079fa` was normally
fast-forwarded after its full candidate CI test actually passed. The
subsequent corrected combined candidate `471cb8dc`, run 53037473982,
completed ordinary Clippy, Nextest and Python stages but failed the new
ordinary Bundler source fixture during the existing offline worker step:
11 worker tests passed and one failed
(`bundler_metadata_only_exact_pair_and_range_maintenance`). The existing
log filter retained the failed test identity/count, not the precise
diagnostic; no cause beyond that observed failure is asserted. Do not
fast-forward this red candidate. The next candidate will preserve its
commits and the same-run bounded ordinary diagnostic and require actual
success, with no worker skip or human-only artifact publication.

The next integrated ordinary source `2de7f553fc4a44432563c6cd8ca38e213b2e1dc4546db38fe6743505cbf7c725`
includes the exact original Pi graph/lifecycle. Its full official
all-target/all-feature Clippy passed with warnings denied, 53.03s;
doc gate zero tests passed; ten selected ordinary graph and metadata
library tests passed (610 filtered by the explicit selection).
The prior complete disk-bounded 1,879 ordinary tests and 35 documented
skips belong to the previous production source. C's exact typed Pi
native gate independently passed 661/661 +13 skips and strict Clippy,
and A replayed the same exact local branch with seven scoped ordinary
lifecycle observations and no remote operations. A optimized baseline
build for normal npm performance is ongoing; final exact whole-suite
revalidation remains required.

The optimized ordinary source `2de7f553fc4a44432563c6cd8ca38e213b2e1dc4546db38fe6743505cbf7c725`
built with the official 1.101.0 toolchain, locked/offline and the same
mold flags as the ordinary npm performance candidate (no path remap);
actual release build 3m50s. Immutable native SHA-256
`b5e3f14c930a5838dbf6bde44619295e6424d64c4e9de95796aea01920c9f3da`;
helpers group benchmark `e1cb2ef8416841bd9189a20ea7848aa6faf1b8b23c0a14712939ed8d432bf610`,
provider action history `a3a6b6957be7a330fbf8236b91f6334f9945e96ce58ee07e943c0df1cf2b78de`,
provider memory `270fe1aa952170f28177ece27e3d8110c6a38f53610ef4d9f8c5eff3bec101fe`.
This establishes the frozen pre-change baseline, not an unmeasured
performance improvement. The independent ordinary npm candidate will
be built from this exact parent and measured only after all host
work explicitly stops.

The failing hosted ordinary Bundler fixture now emits a bounded fixed
same-run stage/status diagnostic; its root cause is not yet established
and it remains unverified until the next exact candidate CI. No new
solver invocation, runner setting or stopped independent task is added.

### 2026-12-31 21:20 UTC: exact hosted and ordinary performance checkpoint

- Main `44d079fadfeec917d9c573703fa219b9258e6ca0f5ce554c79f1db555503381f`: hosted CI 305 and native preview 109 completed successfully. Reference 118 actually failed: ordinary fixed uv comparison reached the version preflight, which exited 1 before lock generation (preceding fixed Pip/uv cases passed); aggregate coverage separately failed its existing minimum. Neither result is a pass; unchanged thresholds, no isolation fallback or host-setting changes. Exact candidate `73bb25928d073ebcbdda6f569a3bf9c66a4711504d4a4390786b4a6c88e594d8` CI 306 remains in progress; formatting, Clippy, full Nextest and doctests completed successfully, later worker stages pending. No forward update pending those results and the already recorded relative-path correction.
- Separate ordinary npm multi-manifest candidate `793b9efa5124118f92e77ca1066a9d14469591adca9e5d756452f53f95fcbbf9` against exact `2de7f553fc4a44432563c6cd8ca38e213b2e1dc4546db38fe6743505cbf7c725`: first quiet comparison and 4,096-dependency four-plan control exit 0, binary digests stable, all observed output bytes equal. 512-update median improvement 16.8x (2×256), 6.89x (8×64), 15.16x (1+255+255+1); small four-update case worse, 32×16 p95 worse, control throughput -0.73%. Raw evidence independently preserved in `25db7f114ef0578ec942ef0a948e6de39731ee7fb4b309f3e90b1fc77a8a940c`; repeat and integration pending. No universal performance claim.
- Ordinary native UV then original ESLint current-pin component gates serialized after performance quiet release. No stopped independent task restarted.

Reference 118 actual aggregate: lines 62,218/75,114 (82.83%, minimum 85%), functions 5,803/6,847 (84.75%, minimum 85%), regions 77,370/94,920 (81.51%, minimum 80%). Current ordinary source-tree oracles run outside the instrumented Rust suite. The next normal test integration will reuse the same independently observed positive fixture paths and existing expected results inside the ordinary Rust integration suite, without reducing the thresholds, expanding the stopped work, or introducing external source/registry execution.

E exact UV HTTPS typed ordinary lifecycle independently passed official 628/628 +13 documented skips, Clippy and fixed local TLS reference comparison, with two exact local branch/stage/restore cases and retained generic holds. Source `58e970fcde8e03e48602f7a5aad73b7cdb5eb6c58628a7e56e724b4743c41868`, evidence `96d2a81dcc921b5d992ddc4ced88f0cc1a81203a518002f9a3c70b35a3f2c077`, immutable binary SHA256 `7db5a3b4be947be6cda5890f06dcf5d92cf29aa66eda0a9cfb27da1d1286f327`; incorporated additively in local `4746ade8`/`06462d9c` with both OriginalPins and UV typed variants preserved. The combined exact candidate remains untested and the distinct hosted UV version-preflight failure remains open. No remote stage/real install.

### 2026-12-31 21:26 UTC: exact ordinary candidate still blocked

Exact branch `73bb25928d073ebcbdda6f569a3bf9c66a4711504d4a4390786b4a6c88e594d8`, CI 306 / test job 164235856339, completed failure in the new ordinary Bundler worker case (11 passed, 1 failed, 9 filtered). Fixed bounded same-run diagnostic `{"failure":{"reason":"wrapper_check_failed","stage":"local_image_inspect","status":1}}` confirms the pinned local image inspection phase, not lock comparison. Existing earlier Rust/preview/Python and worker steps completed; no claim for Bundler. Next source diagnosis is limited to pinned image metadata/normal output compatibility, with no host settings, isolation changes, fallback, skipped check or red main advance. C concurrently independently reported both exact original local component fixture comparisons (Pi and ESLint definitelytyped) on one native build; official targeted and lint gates still pending at this timestamp.

### 2026-12-31 21:40 UTC: ordinary candidate and independent verification branch boundary

Exact ordinary source candidate `93ee425bb66cf0f2fe5e1c8dc67c9cf7a290b12e4eeabb55a193f1c565194a83` (tree `048e2af068d765bd1424f8add527137203a3ffc64898fdb510f9f913152e8364`) preserves all 69 commits after 44d, including exact Bundler image-ID representation proposal, UV preflight diagnostic without fallback, UV and ESLint local scoped receipts, relative path correction, and the four actual independently passed ordinary offline frozen-source Cargo integration tests. CI 307 run `53041980824` in progress at this timestamp. No main update until ordinary candidate gates and remaining known constraints evaluated.

An isolated verification-only remote object `ccf5882680dd80d5e599ce79e373a8ea1d2058b2f6301e8a9cab678ab9c9dae2` (tree `52f70188c4cdfe73c6fab7649d77d67b125f2a3aa82359fcc192377992fd90b0`) is exactly one commit ahead of that source candidate, behind zero, with exactly one changed path `.github/workflows/reference.yml`. On its dedicated candidate branch only, existing aggregate ordinary coverage and fixed offline Python reference are serialized in the existing coverage job, preserving actual failure statuses. Main's existing conditions/thresholds and runner/permissions/concurrency settings are unchanged; the probe workflow commit remains outside the main-bound source history. No extra fuzz/verification/upstream jobs on the dedicated branch, no manual dispatch. Dedicated branch trigger pending completion of existing CI 307; its result cannot stand in for the separate eventual main Reference.

Independent ordinary npm second optimization candidate `f51e17abb5c5c5aeb5af81524cad4da5cfb580e7942cc9315bdd6b279d953391` against the same exact `2de7f553…` baseline: 24/24 focused tests, Clippy, fmt, and 11 quiet replay runs exited zero. All 672 patch and 32 plan observed outputs preserved. Four 512-update multi-manifest shapes 79/80 candidate faster, medians 19.94×/5.18×/2.20×/17.87×. Additional 100 single-manifest pairs median 6.289→6.302ms, CPU −1.5%; small 100 pairs 3.408→3.672ms, CPU −5.6%, p95 worse and order imbalance, so no small-workload no-regression claim. Still separately preserved, not integrated as accepted optimization. C resumed exact mixed original component normal verification after quiet release; E continues source-only fixed ordinary scope design.

2026-12-31 21:44 UTC: CI 307 exact source candidate actually completed failure, test164243372783, ordinary worker stage. Prior fixed local image identity gate advanced to the next stage; now fixed diagnostic `{"failure":{"reason":"offline_source_unavailable","stage":"paired_before_lock","status":17}}`, other11 worker tests passed (1 failure, 9 filtered). No Bundler actual success claim. Ordinary inert fixture local source diagnosis remains pending; no network fallback/worker privilege or isolation changes. Existing CI ended, so the dedicated independent candidate Reference probe branch `agent/a-ordinary-reference-candidate` was created at its exact workflow-only commit `ccf5882680dd80d5e599ce79e373a8ea1d2058b2f6301e8a9cab678ab9c9dae2`; no main update, and that verification-only commit is excluded from source history.

### 2026-12-31 22:15 UTC: independent ordinary exact integrated gate

- The unfinished new Bundler fixture and its five source/test/logging commits remain on a distinct retained candidate; existing main `tests/artifact.rs` and `.github/workflows/ci.yml` were byte-identical in the separate independent branch before any further additions. The common production sources, Cargo manifest/lock and main Reference workflow were byte-identical to the original full line. Remote independent source `872beaceb1122d42781ca566053d8b3c91caf18e9bbdf4d23038a72848d0ac78`, local `3bdf559b3042eb34aa3b58cd207cda20442361740724f3d07ff938d47e1594a6`, tree `15bfeed370f9c5ac003ffec919c08dd22331d95c5a980934b234a8af2690f9ea`, additionally integrates actual mixed local original component, historical original read-only archive-bound graph, six offline ordinary original-source test fixtures, and fixed Helm local component. No new Bundler case is represented as passing. Exact diagnostic CI 309 on separate `cf32e1c1dec324a6049794d98ac263040636dcccc941e017eb89d21bcb120fef` measured Bundler **2.6.9**, paired-before-lock `offline_source_unavailable` status17, eleven prior workers passed. Exact upstream 2.6.9 source explains that explicit add-checksums requires source metadata before local cached resolution; corresponding checksum behavior with remote rubygems.org in a closed network is unsupported in this fixed tool version. Preserve existing checks and open fixture; no flag weakening/retry/fallback.
- Official Rust 1.101.0 exact candidate tests: first 105 integration targets plus lib **1249/1249 +28 documented skips**; private output cleanup; remaining 103 integration targets **644/644 +6 documented skips**, total **1893/1893 +34 skips**. Both native debug binaries SHA256 `571a6c662de96e276318a18feee8e078e7d8956b2e5de1b79b7f3fee2286c324`. Both actual logs SHA 5601b5d555f4af9f6aaf84d6c81db9c289c5ea9d607f83da1f8d1fe8610b51a3 / 8c0edaf8f998ddd3648f60d35d14b1078fd91f6ddbb2e741125e0d150d075e12, all six ordinary source/graph positive fixtures passed. Exact all-target/all-features strict Clippy 1m26s, fmt and doctests (0) passed. Optimized binary and three examples built 4m43s. Native `5aac22a1fd3d38148be16495ff6b871516a6083a124b6713f682258ce7370d52`, grouping helper `e9bb542371c94eb1c5b49a697c512406735e93fbf0b0520bcdd1fc27dbb44ebb`, action-history `27686ae78d394daf3a58a764b1befd3dc86ebc94dbfb0e7291c7c23a0a1e20d7`, memory `9be992ec67bc5679cef60b48d083691257660fa4571138501b64f8ceb1bccd93` preserved. Only own private completed generated output reclaimed.
- Actual optimized pinned Renovate source+native shared reference wrapper (`Node24.22.3`, fixed public/synthetic inputs, exact native digest above) **exit0**, ten scopes; [raw JSONL](ordinary-reference-evidence/independent-3bdf559b-source.jsonl), SHA `2e627529ad8cc0c5a0cab057cd3ee51b8c72164c1a24f3069bb4d2f4347ba98a`. All source/native field and byte comparisons exact: full raw-pin70, ordinary68 branches/153 members, supplied joint103 branches/195 members; complete actual repository trees 50 declarations (41 lookup,9 skips), 202 flattened/79 branches/168 retained, 26 first+8 pending drops,12 equal-value occurrences; literal158 changes/89 changed file instances/9 worker holds/1 actual source Docker literal error/78 completed literal sequences. Pi3 exact locked pin local target tree `acc9d4f3…`, ESLint2 exact graph target `222c5f5f…`, mixed9+observed checkout exact target `a25bf1da…`; all three actual create/retry/stage2/withdraw-restore and immutable HEAD/index/source roster; Pi ordinary scoped intent decisions exact. Historical original PR35 separate 14 flattened/4 branches/14 members and 13 literal steps changed/1 worker hold. All real-registry/whole-worker/remote/publication authority flags stay false; no real external operations. This is actual complete bounded ordinary source/lifecycle comparison, not whole original end-to-end install/SCM fulfillment.
- Verification-only Reference119 exact prior candidate production passed unchanged aggregate floors: lines 69,998/79,990 =87.51% (85), functions 6,410/7,220 =88.78% (85), regions 85,281/100,367 =84.97% (80). Independent fixed UV step subsequently genuinely failed `namespace_unavailable,status=1` before solver. Existing local pinned UV solver and typed evidence stays distinct; hosted gate remains unmet, no alternative environment provisioned/host settings or isolation changed. A newer exact workflow-only coverage candidate `cdf10c1ad393fe37117b8a69af2e89a168fcb39d990e4216824a481f08c96d73` has only Reference workflow diff against independent source `872beace…`, no UV repeat. Reference120 actual coverage job failed before aggregation due pre-existing instrumented library test reporting `Unavailable`; 607 passed/1 failed/13 ignored before exit101. No latest coverage percentage or pass claimed; previously measured counters apply only to earlier exact source. Existing normal CI310 is independent and pending. Probe workflow commits never enter main; no main update.

2026-12-31 22:19 UTC: latest independent coverage-only verification branch `cdf10c1ad393fe37117b8a69af2e89a168fcb39d990e4216824a481f08c96d73` normal CI 310 test164257326265 **actual terminal success**, 1893/1893+34 skips, Python922, all **11/11 existing worker tests** passed (9 filtered), actual package/recovery archive SHA `73d56b09e451fb3735b5de19b865ca4cc15c1e10646b18b434caf5a583be9045`, binary `51cbfd78e0daeccae5263425b7e3c09f9c61cc6befdc64b4dd20840c7783586b`, exit72/restored/refused/source unchanged/no retry rename. The sole probe Reference workflow file differs from main-bound source `872beace…`; the result is distinct from Reference120 (failed before coverage summary), from the separate uncompleted new Bundler fixture, and from the known hosted UV namespace failure. No main update or acceptance relaxation. C independently verified the later historical local component (review457d…, target28beb…, exact two changed paths/18 unchanged, seven frozen ordinary positives, strict Clippy) and integrated source/tests with future shared reference replay; that additional combined exact source awaits its own gate.

Separate local AC-02/06/12 actual revalidation on immutable optimized `5aac22a1…` passed the documented contract/interoperability/provider inventory, locked dependency declaration, disposable upstream refresh/revert and fixed public migration+age oracles. See the [acceptance evidence](acceptance.md#ac-020612-separate-local-revalidation-2026-12-31-2226-utc) and raw `docs/ordinary-reference-evidence/independent-3bdf559b-*.json`. Final main gates remain distinct. Portable official Gradle/Corretto archive exact verification and synthetic fixture preparation are preserved in the ordinary artifact docs/static verifiers; existing isolation preflight returned status1 before any JVM/Gradle process, no alternative execution or host change. The unverified runtime draft is deliberately held outside this independent candidate; both existing Debian provenance and actual solver/runtime gaps stay open. Existing hosted UV namespace case remains open pending owner decision.

### 2026-12-31 22:49 UTC: exact independent normal CI and additional local ordinary controller

Exact independent plain source branch `019bcfd2a2e65b82cbdd7a89d03d3587336d7c3799899f2918fb5281a7644974` (tree `f5dddc359bca80ff76fa39be46a2c22f8309bc328f81e54f5a248ee2ba998b4b`, no probe workflow change, no unfinished new Bundler feature) routine CI 311 / test164268300651 **actual terminal success**. Full hosted1894/1894 +34 documented skips, Python922, existing ordinary workers11/11. Actual archive `6ceee7de848589c3694099d599412b0d00e629c8f1f52b575c8bdab12100a5b8`, native `a30f037b17938e03e803de65eaf0ebe6874ce142efc4a7691b0bb2a6ea2a939d`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`, recovery exit72/restored/wrong-pin refused/source unchanged/no retry rename. This is a successful exact ordinary source candidate, not a main acceptance or a pass for separate Reference/UV/new Bundler failures.

Subsequently exact source evidence on the same inert original ESLint tree, existing immutable historical local binary `71f82e1a…`: three distinct source observations and reviewed target trees coexist, three create/retry, eight stage checks, withdraw/restore historical candidate preserves both other branch refs/commits and original HEAD/index. Separate optional ordinary controller callback actual24/24 observations (8×3), each attached to stage-checked existing local receipt, source member opt-out, source zero unlimited, trusted synthetic cap2 hold, scoped create/existing/dashboard/cleanup intent, all actual whole-source incomplete held, zero real remote operations. These new scripts/docs do not change production. Full controller reconciliation of all actual common-current source branches remains under development: preserve unverified maintenance/Docker/regex rows as explicit holds, not omit or manufacture authority.

Separate ordinary performance verification is not adopted in this plain history. Root authorized exact same-latest-source pre/post candidate comparison: plain local `e58a9424…`, example-only baseline `12e9aa24…`, sole candidate production diff `src/publish.rs`, nine measured commits including all adverse results in separate local `e2659df7…` / remote `e23445518…`. No single-path no-regression or AC15 completion claim until exact integrated function/performance results. Existing hosted UV scope remains unmet pending owner decision; no new environments/privileges or retry of absent isolation.

2026-12-31 23:08 UTC: exact complete original common-current ordinary native roster actual 2/2 and nine normal frozen positives9/9 +strict Clippy/fmt independently accepted, C immutable2d1eb26f…; plain integration source local `6a0b7865…`, remote `09dd3897b36aa7147cd9b85b118f7aed47824b0a2fe9e51e039047747a02d8d3` normal candidate branch ahead126/behind0, routine CI pending. All unavailable rows explicitly held and no actual whole/remote authority. Five exact public checkout direct Git blob reads (5,682 bytes, seven total attempts including bounded transient timeouts) independently reconstructed the exact official tree, source receipt SHA `ab56e02365f79a63e24b9657c5ffd44d78cd41aadf811bdf23c6cbf982a547da`; metadata fixture SHA `e450326b8d2bac93d2a15a0754f7f62d0b6378f9a85851d0ea71765dd569163a`. Separate tar mismatch remains unconfirmed and no archive/native claim is made. Actual source evidence only; original workers/runtime and external publication remain held. One further ordinary matcher performance iteration independently underway, no candidate adoption until measured.

### 2026-12-31 23:35 UTC: exact ordinary whole-roster and UTC-hour integrated source gate

Exact plain source `31c1c41f727ef3c5a62db1dc9738d0ead3d10b55e294616849d73538ba1424e5` (local `2acd5ed1dd053adec20e5e3267998239b295aa2e77b3c0b49e116dc0336aa213`, tree `97396c0787390951ae46cf70dfdd55317e459800b26d08d6614646828854056c`) routine CI314 / test164285818999 **actual terminal success**. Full hosted1898/1898 +34 documented skips, Python922, all11 existing worker tests passed (9 filtered); preview archive `a6734f41c94e28dc1ed0a9e6dbd2ff5b4a5818426b45a2866654dbf211a3cb72`, native `3931d297763a1149b6a749c379f6b99a20456b5f735406a763af9356b6a0156d`, actual recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename. This is an exact plain normal candidate without performance adoption, new Bundler fixture or workflow-only probe. Existing main/reference obligations remain separate.

Same exact local production official Rust1.101.0 fmt, all-target/all-feature strict Clippy1m34s, doc0 and optimized CLI build5m10s passed. Optimized SHA `076a0188163c683cdb3f160e84fef892932c4b43653090fefbe02cc3729a2f8f`. Actual complete fixed public source/native wrapper and separate UTC-hour comparison both **exit0**. [Raw source JSONL](ordinary-reference-evidence/independent-2acd5ed1-source.jsonl) SHA `96309f06e93c56a4f51fc0fe53bfd80ec95e1b723f7c9d0051773c7a2e266941`, [UTC-hour report](ordinary-reference-evidence/independent-2acd5ed1-utc-hour.json) SHA `162e4060eb6be82f8a91effe5b38056b8050a4be0f7496e7243efab36a1d2103`. All previously measured raw/ordinary/supplied/full-tree candidate+literal source comparisons exact; four typed actual local components now independently replayed (Pi3, ESLint2, mixed9+observed Action, historical compare-versions). Historical target tree28beb0…/review457d2c… exact and other18 unchanged. Complete two original common-current read-only controller reports: ESLint3 branches/13 members/2 typed local/1 unverified held, Pi4/7/1 local/3 held, both one maintenance lock owner (Pi two source proposals), actual original fixture refs/head/index/dashboard unchanged, live registry/source, workers/runtime/whole artifact/remote false. UTC-hour actual10 cases and legacy count equality: strict source boundary excludes exact hour start/includes now, counts repeats; ESLint zero hourly limit unlimited, Pi two holds at2/3. No real remote operations. Only private generated compiler output reclaimed and immutable binary/log preserved.

Additional source-only evidence descendants (no production change): pinned Renovate actual common-current presentation 7 branches and 20 source members, exact raw source presentation SHA `ad43171a9c377d25d9e88bf414a7aeb8f0755201d6eebb1902c48ad2f30206c6` (commit table9+2 npm only, PR update table19 rows, labels/reviewers/assignees observed empty, title=first commit line); native optional presentation draft pending actual. Fixed SDK10.0.405 independent central NuGet single-project inert old/new/frozen restores actual2+1, raw schema2 net10.0 fixture SHA `6d1747a336fc174ffeccfd603996e17b2b12cb5f6356638d99f6a82ddc475d79`, selected central props and lock only, versionless project and retained row unchanged; native sealed local draft pending actual. Real pinned upstream two-project fixture with missing archive receipts stays held. C source-auto ordinary rebase mocked source11/11 actual after preserving first two harness failures and correcting synthetic label/array envelope, native12/13 positive gate next. No actual rebase/remote, no changed existing authority. Existing hosted UV and instrumented coverage unavailable, new Bundler feature held separate; no main update.

### 2026-12-31 23:42 UTC: normal source-auto rebase local integration

Independent fixed-source ordinary rebase intent: pinned mocked source **11/11** and native **12/12** (twelfth native pending suppression), optional source-aware policy, old API result unchanged absent opt-in. Targeted original normal Nextest **13/13** with no skips, strict Clippy and format passed; exact tested source `fe570536e4b3fdccc74a74c7159dcbd11e7e2d4a3c37814c91378376778cb15d`, actual immutable binary SHA `b12393e15b4cb28d1a617b1ae052334474b46dbbba1e887c37405422b527eba7`; preserve the first two source harness errors and their bounded ordinary corrections, as documented in [the independent actual evidence](original-source-auto-rebase-lifecycle.md). Source mode/precedence, exact scoped source config and checked prior local group/head/rebase intent are observed, not actual remote rebase or authority. All production and independent fixture files byte-identical to the locally tested source after cherry-pick. Existing reference comparison wrapper adds this ordinary source/native comparison without changing workflow, runner or thresholds. Combined final gates remain pending, main unchanged.

AC10 generated capability ledger revised to record verified actual Bun private-mirror, Helm frozen local, UV private HTTPS local and original npm component scopes, while explicitly retaining generic/full source/runtime/remote and hosted UV holds. Exact generator verification and all three existing ledger tests passed. This is not full manager capability acceptance.

### 2027-01-01 00:13 UTC: integrated ordinary presentation, CPM and closed-history evidence

Exact local `4d179de2f83e055617010655d443b970729fc8b61102ba80d663d1a7ca64fb90` / remote `7a6ea2233d28af77c38422016b14190bff123b24f51f947840338da880a1aa2c` / tree `09588e97ada901f9a2e7167e4ccd586186f11f70c43b92ed4066d9287d893c76` ordinary candidate, ahead177/behind0 from unchanged main. Official stable Rust1.101.0 format, all-target/all-feature strict Clippy1m35s, doctest0 and release4m57s passed. Immutable executable SHA256 `88b2716b03eb1a291a2dbeb30dc1d02e7abb2b5e4dd91ff413a5f1ebfe9f9bb3`. Exact same binary and fixed Node24.22.3 reproduced all prior original source/literal/tree/typed local components, *including* optional reviewed presentation7 branches/20 members and no actual source artifact/remote claim. Same actual native and fixed source UTC10, automatic rebase11 source/12 native, closed-history11 source/11 native, and CPM fixed SDK capture two local Git formats all **exit0**, binary rehash exact. Separate CPM actual candidate frozen SDK in each format was independently measured at E's candidate, not rerun by this fixed-capture combined replay. Source rows remain held if whole source/artifact incomplete. Raw source/UTC/rebase/closed/CPM reports preserved under [ordinary-reference-evidence](ordinary-reference-evidence/), prefix `independent-4d179de2`.

Independent routine CI315 run53058898701 test164298767519 **actual terminal failure**. Existing copied-tree compile stage `mutate_dispatch.py` returned Rust missing-file error for the new production closed-history compile-time fixture path before this step's executable build. No test waiver, modification, retry or new mutation execution. Local integrated success does not overwrite this hosted failure. Ordinary production portability repair `292799ae`: runtime data now adjacent to source module with exact byte-identical independent captured fixture retained; both SHA256 `222080099b5c9f9f68808f6cceefe0eed5507a9ccfe6843c74846a8f2833a4c3`, existing ordinary positive test additionally checks equality. The source data and semantics stay unchanged, CI/test configuration unchanged. This repair is not yet combined-verified. Main not advanced; prior UV namespace and coverage holds remain separate.

CI315 preceding ordinary summaries were confirmed from the exact same job: hosted Nextest **1903/1903** +34 documented skips, doc0, and Python **922/922 OK**. Overall CI remains failed; the preceding positive summaries do not change its result, and later steps were not demonstrated.

### 2027-01-01 00:44 UTC: exact ordinary combined candidate normal CI and source replay pass

Exact local `71ab36faf4bbb350b39886e98e91f4d11cf1eccb29163aeeee22e0da97f6d5f4` / remote `5b3e80859d3192928adf52451cdaa27daae96f02105465f798be279d085e37c5` / tree `5073da1c28f4d031611e23fb1f3cb460ff2acd7ee475b7d8d47a6f16e525e861`, ahead200/behind0 from unchanged main. Routine CI316 run53062512064, test164310658303 **actual terminal success**: hosted1906/1906 (one slow passed) +34 documented skips, doc0, Python922, all11 existing ordinary worker cases. Preview archive `69ef3109225919340d7441e15412b01427720788639f6a5a4e8385e4be21ec0f`, binary `e9463cb25bd0bd5ce63eef9da5e0bed19eac8a3a60ae107d609262a8df8acab7`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`, actual recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename. The actual preceding CI315 failure is retained; this later normal candidate contains ordinary runtime asset relocation with exact identical independently captured source bytes, not a waiver or change to workflow/test criteria.

Same exact local source official Rust1.101.0 format, all-target/all-feature strict Clippy1m23, doc0 and optimized release4m49 pass. Immutable SHA `33c2b45bbe63fc7c623538440d3b83d44c52bc407fa38d9fdfc8a01b8a7db86f`; fixed Node24.22.3 whole source/native wrapper and all separate ordinary comparisons **exit0**, pre/post binary hash unchanged. Prior complete tree50 declarations/41 lookup eligible/9 held; complete branch202/79/168, literal158 changed/89 files, all four prior typed local original components exact; whole controller presentations7, static body14 (six ESLint/eight Pi), dynamic/full PR body/whole artifact/remote held. UTC native10; automatic rebase source11/native12; closed history source11/native11; manual rebase source12/native12 +8 native ordinary hold states, real rebase/label/PR actions0. Single CPM SHA1/256 and shared CPM SHA1/256 fixed source capture local Git replay exact, selected central props and affected lock bytes only, two shared owner project files untouched, branch/retry/stage/withdraw/restore, no actual SDK process in this combined frozen-capture replay (independent E source/candidate SDK checks already measured separately). Raw nine reports preserved `independent-71ab36fa-*` in [ordinary-reference-evidence](ordinary-reference-evidence/).

Independent shared CPM source old/new4+frozen2, both source owners candidate frozen4, actual native 8/8 units plus 33/33 prior CLI, strict Clippy, same-native previous single SHA1/256 fixture pass. Exact original root shared two-owner scope; arbitrary complete canonical owner roster still open and under next ordinary source comparison. Independent static templates7x2 actual, native15/15+Clippy; direct public source fixed Node24 LTS separate original Pi scenario source actual5 branches/8 members, one independent .node-version candidate and four prior unchanged branches/holds, native full comparison pending. Separate complete original dashboard metadata actual common7 plus historical4 branches and full 20/30/20 inventories, pure detected metadata, ordinary renderer native comparison pending. No external operation or generic authority grant. Existing hosted UV namespace and latest aggregate coverage remain open, main unchanged.

### 2027-01-01 01:21 UTC: exact Node and dashboard refresh, canonical CPM owner integrated normal candidate pass

Local `d75cc5f73b515f691d8bd38f09c410d602606401705062f3567dc5c7b084f7e6`, remote `37af37ff0ae7c5376e2a81ff88150b774198838f8afde5e0702127f7ed2bcef0`, tree `c1e235e3524fab9890b8b1eb992d0276b59c3ce4addf842c68fa4d1f2d5ba23f`, ahead235/behind0 from unchanged main. Routine CI317 run53066748776 test164324498769 **actual terminal success**. Hosted Nextest1915/1915 +34 documented skips, Python922, all11 existing ordinary worker cases. Preview archive `0135d14ce8c5780f9846b33ff34bb369f88660295f86f254c06d3354b28cf346`, binary `e68c1b4b22bd9631e1befb62e13b374207f07d6785bf859e029142697ebc20db`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`, actual recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename. Earlier CI315 red, CI316 green, this exact later candidate separately observed.

Exact official local Rust1.101.0 format, all-target/all-feature strict Clippy1m26, doc0 and release5m01 passed, immutable binary SHA `ed31057886ab7fd8a649d3decb1963b447f4fcfcc77faa6a17038502d1395269`. Same binary and fixed Node24.22.3 ran previously verified raw, complete source/tree/branch/literal comparison and all original typed local components **exit0**. New actual integrated original Pi node scenario five branches/eight members, exact selected .node-version24.19.0→24.22.3 only, 19 other blobs untouched, retry1/stage2/withdraw-restore1, four other branch scopes/holds and engine range unchanged. Whole original presentation seven and static body14, UTC10, auto source11/native12, closed11/11, manual12/12 + eight ordinary holds, dashboard body3/3 and refresh7/7 source/native all matched. All read-only/synthetic scoped operations preserve actual no remote/issue/label or full live source/worker authority. Three CPM ordinary fixed source scopes (single/shared/canonical roster) each SHA1 and SHA256 exact local lifecycle replay; canonical three-owner exact props + affected2 locks changed, four other source blobs unchanged (including unaffected third lock), prior1/2 dynamic read-only scope comparisons. Earlier actual fixed SDK candidate freezes are separately measured; no additional SDK runtime in combined fixed capture comparison. Pre/post binary SHA equal. Thirteen raw source/ordinary reports in [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-d75cc5f7-*`.

The next source-only ordinary Node raw index parity actual pinned six-row datasource comparison and three complete original Pi scenarios observed (normal LTS newest, synthetic non-LTS latest, synthetic recent age); native raw response adaptation pending. Next CPM project-reference graph actual six SDK generated locks preserved with initial expected-shape mismatch: downstream actual schema2 CentralTransitive row and Project edge requested range differ from expected ordinary Transitive. Actual raw source result is **not a pass**, no frozen result yet; later scoped only three frozen with retained exact source data pending. Stop-updating label source-only ordinary lifecycle precondition pending actual gate. Main unchanged, hosted UV namespace and latest aggregate coverage remain unmet; existing performance and other independent holds remain separate.

### 2027-01-01 01:55 UTC: exact ordinary raw Node, stop-updating and ProjectReference integration pass

Local `a909f99599c663001f16a7e5a1fc143ffb762968bf5a3336a53f4e55c495f092`, remote `73190b6826a4e15c79c623d274840472392386f5b9d874e213d39f2be5544401`, tree `a9ed285d37fb17e05a7081f5d658b5737baf5e37f16d25cca5253281633b641b`, ahead257/behind0 from unchanged main. Routine CI318 run53070569815 test164336855876 **actual terminal success**: hosted Nextest1921/1921 (1 slow passed) +34 documented skips, doc0, Python922, existing ordinary workers11/11. Preview archive `8608822799ce6d8c9dd7767c374a50560ed48b98fd0fc10fca214956df0e24ef`, binary `138a43e8d28b73030c4766049e4e1a04322094d09ea8474342336e1540ee8d7b`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`, actual recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename.

Official same-source Rust1.101.0 format, all-target/all-feature strict Clippy1m22, doc0, release4m52 passed; immutable binary SHA `6c060d930c84f0ca84327b0fd1f857fd823857226e81abf0e4bb4ddc5cca4041`, preceding exact d75 immutable `ed31057886ab7fd8a649d3decb1963b447f4fcfcc77faa6a17038502d1395269`. Same fixed Node24.22.3 full original source/native comparison, all prior original actual local components (Pi3, ESLint2, mixed, historical, Node one-file), static template14, exact raw Node source4 and old normalized4 byte-for-byte on prior binary, lifecycle UTC10/auto11+12/closed11+11/manual12+12+8 holds/stop12 source+12 native+2 separate ordinary held, dashboard body3/3 and refresh7/7 all **exit0**. All four CPM fixed captured source scopes (single/shared/canonical roster/one-hop project graph) SHA1 and SHA256 exact local lifecycle replay; downstream ProjectReference actual CentralTransitive and Project requested range bytes, three affected paths, four unaffected paths preserved, same prior local retry and stage/recovery checks. Combined frozen capture excludes SDK regeneration; separate independently actual prior graph SDK source6+candidate-source frozen3 and actual committed candidate frozen6, verified both Git formats, 11 units+33 prior regression pass. Raw sixteen reports in [ordinary-reference-evidence](ordinary-reference-evidence/), prefix `independent-a909f995-*`; all actual remote/issue/label/runtime/whole-artifact boundaries unchanged.

Next ordinary source-backed work: multi-hop ProjectReference plus direct overlap actual SDK source not yet run; fixed source internal-check age gate across seven app branch pairs source-only ready; GitHub release metadata ordinary fixed source adapter/plan/edit/replan 12 actual cases complete, native draft awaiting gate. Current hosted UV namespace and latest aggregate coverage remain unresolved, broader ACs not marked passed; main remains unchanged.

### 2027-01-01 02:26 UTC: integrated ordinary age gating and GitHub release metadata pass

Exact local `fd17c4c542a60f982be29df4679dc6d8abb378920377529824c8ea23ce4f52be`, remote `1c41850c38a776ec7f9d5bbb16127f88ad70fe6a0aab4cbe52dfb7ec493861e7`, tree `b297b77cdf9c4c52ae358e5b1b28c830f9963d7da62046d0393b2fc78d65243f`, ahead278/behind0 from unchanged main. Routine CI319 run53073909105 test164347590754 **actual terminal success**: hosted Nextest1929/1929 (1 slow) +34 documented skips, Python922, existing ordinary workers11/11. Preview archive `6f5de12d1a6d2a4caa5680e86a4ed3ae49cbbb8d859ad1a7aac6cef72f40fba9`, native `f1be41fb18213a8d1608c30a7e6edff94c0ee2a48918aa5f293411b8293c00c7`, actual recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename.

Official same-source Rust1.101.0 format, strict all-target/all-feature Clippy (1m36), doc0, release5m40 and exact ordinary integrated wrapper exit0; immutable SHA `dc30bfd1b5c2dc1e96198f977047029c6b375be2c9918599b25fda609c4b34ad` verified before/after. Prior fixed original source, all five typed local scopes, presentations/static bodies14, raw Node4 and normalized legacy4, UTC10, auto11/12, closed11/11, manual12/12+8 ordinary holds, stop12/12+2 ordinary holds, dashboard3/3 and refresh7/7 all retained. Source internal-check age gate actual14 source comparisons and eight native snapshots: ready7, pending7, unrepresented2, existing ready4 and pending4, no remote operations. GitHub release metadata fixed pinned source12, native36 new and72 legacy wire commands exact, three literal managers' selected versions and unchanged legacy wire. Prior four CPM fixed captures each SHA1/256 actual local lifecycle exact. Separate SDK regeneration not repeated. E's multi-hop original source raw8 generation hold then strict corrected frozen4 success preserved, native pending. Raw18 ordinary reports in [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-fd17c4c5-*`.

New ordinary generalized app membership, multi-hop ProjectReference and NVM/nodenv native gates pending; no main update. Hosted uv namespace and aggregate coverage still unmet, performance and independent Bundler/Gradle holds separate.

### 2027-01-01 03:05 UTC: generalized source app ordering prerequisites, CPM linear references and Node literal paths integrated

Exact local `d80d41799eaacf8b092587e029597f5f2aea2ccb3f4c571fcdc077ed9ebf71f1`, remote `dc633b9dbfd26e914c9f8d3ab548bd745c061bfc259abe113815c4f8602efe5a`, tree `9eac93dc145264723df9f431a1e0042676e3a9f7c0c803061b8d51ada7a69c3b`, ahead298/behind0 from unchanged main. Routine CI320 run53078294934 test164361742455 **actual terminal success**: hosted Nextest1939/1939 +34 documented skips, Python922, existing ordinary workers11/11. Preview archive `9ac1c50c76ffe884a21a632cec786e3aba54a3c258985f972c2a7829848e3a15`, native `508d5d530bde140d44b388c27d930c77d9094202206ed5d376b092cbe5460c4b`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename.

Exact same local Rust1.101.0 fmt, all-target/all-feature strict Clippy2m02 pass. First local doc build terminated by SIGKILL when private tmp filesystem nearly exhausted; retained original failure log, reclaimed only that own private generated target, repeated unchanged doc test using independent target with debug symbols disabled; official doc0 success (2m06 compile). Separate official all-feature release6m01 success. Immutable SHA `67d9f805858a5e19f3671e377b5238ea3ad530e101b0c95cbe8e1e58a3c4b08b` before/after verified; exact fixed ordinary integrated wrapper exit0, no tracked changes during gate. Existing fixed original/typed local/Node raw/closed-history/rebase/dashboard/internal-checks, GitHub release12/36/72 and all prior CPM scopes retained.

Generalized ordinary app source selection now compares all 79 source branch records, 38 represented pure npm app groups / 57 members, 41 explicitly held unrepresented. Independent same-binary source38; six create snapshots31 ready/7 pending; three actual source membership/target updates and three stale former identities held across 10 native snapshots. Old seven-pair independently reproduced. Still no claim of full source priority ordering or real PR operation. Node NVM/nodenv fixed source12 and same-binary native36 new index and80 old wire commands exact, stable/LTS/day/age, source prefix normalization/normal literal edit/replan. Five CPM fixed captured scopes each SHA1/SHA256 exact local lifecycle: linear four-owner chain includes direct overlap, Project edge and CentralTransitive row order/case, exact 4 changed and 5 untouched (including unaffected lock), retry/checked stage/withdraw/restore. Actual independent earlier SDK regenerations/frozen8 preserved but not rerun during integrated fixed capture. Raw 22 reports preserved in [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-d80d4179-*`. No remote/real issue/runtime or generic new authority.

Next prepared ordinary source priority, shared-target project ownership and Actions runtime metadata source comparisons remain separately scoped. Main unchanged; hosted uv namespace, aggregate coverage and other existing open requirements remain open, no waiver.

### 2027-01-01 04:00 UTC: integrated source branch priority, shared-reference NuGet and setup-action runtime updates

Exact local `73a8fc6bfed4f1b7869f51b7038e55d50acd2267fb454fea4c37ca58560308fa`, remote `65827de197a4b048c19b34d2b36329425a1b151081d687750d927b7c4daa5d3d`, tree `dd3c0c3fbf8a13635b72643f32d84ea55f331f4997f8afa86624f789036c8302`, ahead320/behind0 from unchanged main. Routine CI321 run53083767000 test164379308589 **terminal success**: hosted Nextest1947/1947 (1 slow) +34 documented skips, Python922, existing ordinary workers11/11. Preview archive `76ab57425419a066d9630cc5c6a8a581eb894c3c4c2287ed1a06c2e2ea892b37`, native `7107644538fda6094ce6103ea64b3341219195fc51de10c9c292532d8d24d90a`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual interrupted recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename.

Exact same local official Rust1.101.0 format, strict all-target/all-feature Clippy1m39s, doc0 (1m36 compile), release5m25 success; immutable SHA `76097783e7ba9276b9558dec2c2d940bc79a2c39c34d48058961fa2102f8d0b5` verified before/after. Existing available /dev/shm used only for own private ordinary generated compiler output with memory and capacity monitored; conventional scratch evidence and immutable separate. Cargo clean refused both private targets because missing CACHEDIR.TAG; did not override guard, preserved generated targets. No environment setting/privilege change. The exact integrated ordinary fixed source/native wrapper **exit0**.

Existing original five typed local scopes, full source/literal roster, raw Node+legacy, whole lifecycle/presentation/static body, prior source age/rebase/history/manual/stop/dashboard and generalized app source comparisons remained exact. Fresh source priority observation matched fixed witness SHA `63448f75c7b5b2dbbd6a7fe6f4d573fd024c570682addd1a44c62355cafea8fd` (79 source branch records, 38 ordinary app, 41 held) and 18 independent native snapshots matched explicit source order: 93 ready, 21 pending, 71 created intents, 22 quota holds, 2 Pi cases differing from lexical selection. Unrepresented source branches' possible quota consumption remains held. Actions setup-node/go/python supplied release page fixed source re-observed12 actual mocked replays and24 pages; same binary native36 new and72 legacy commands, retained sibling action tag, prior GitHub and Node supplied page comparisons unchanged; no workflow/project execution, remote/complete live catalog unverified. All six CPM fixed captured scopes each SHA1/SHA256 exact local lifecycle (new shared-target fanout exact four changed/five untouched, one outgoing/multiple incoming, direct overlap and CentralTransitive ordering, previous modes retained). Prior actual SDK regeneration/frozen runs retained separately; no solver run in combined fixed replay. Raw28 reports in [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-73a8fc6b-*`.

Main unchanged. Hosted uv isolation, aggregate coverage and other full acceptance conditions still open. Next ordinary source merge flags, multi-outgoing project graph and mixed asdf supplied release inputs separately pending.

Subsequent capacity housekeeping: with explicit owner approval, 4,033 individually identified regular build-product files under the two stopped A-only compiler targets were unlinked individually (locked crate directory names, local inode/link-count checks, zero outside hardlinks). No directory-wide removal. The exact file list was retained in the separate local gate scratch; original executable SHA unchanged. No prior evidence or other lane output removed.

### 2027-01-01 05:15 UTC: integrated ordinary source merge/closed history, asdf mixed tools and non-target repository files

Exact local `581e6ad6a3b6f4e4c5481ca5af3a4b879eeb0cbd801d05e0d3867401e0b33896`, remote `ba0255b9468b0fb6303aff414222166e2e4088e1d3c5b8acb7da1c76810dc108`, tree `0ded7af6f49193da15aae0fb75dc0e65ac0ef6206a9ea5cc0f757eacd89fb058`, ahead346/behind0 from unchanged main. Routine CI322 run53090981125 test164402211141 **terminal success**: hosted Nextest1956/1956 (1 slow) +34 documented skips, Python922, existing ordinary workers11/11. Preview archive `a2fc62e75eaee93c6abd5f077b25142058656528d192b50d26619840b038caec`, native `24a276f66ea68dc78e4856b8590c37d49dfe3bd245ceb95a1fe0da827abb5269`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual interrupted recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename.

Exact same-source official Rust1.101.0 format, strict all-target/all-feature Clippy jobs1 3m35s, doc0 (2m07 compile) and release5m40 success. Generated build targets private under existing /dev/shm; nested initially absent target path correctly tagged by Cargo, normal clean424.9+432.4 MiB succeeded. New deterministic gzip archive SHA `5d17fdd4c8c7060985b6a70c012d9ade23b73ff7dc8a02583589644c0dd41dd7`, separately restored tested binary SHA `476b2907042c318a7022d9a3c6b95b52cf6c860ff7a41e4cb53727007337d0f0`, exact cmp before and after wrapper, restored scratch executable only removed after final archive verification. All previous artifacts preserved. Exact integrated ordinary fixed source/native wrapper **exit0**.

Prior original source/typed components, full candidate/literal rosters, existing ordinary source priority/lifecycle/presentation/dashboard and supplied GitHub/Node/setup-action metadata comparisons exact. New source-derived merge intent12 snapshots, 114 member observations:13 requested, 50 member optout, 13 disabled by trusted policy, 14 pending held, three stale held, two prior explicit rebase decisions matched. All-app closed history fresh fixed actual source79 total/38 represented and76 conditional observations, native12 snapshots:18 source recreate allowed,29 no matching,29 matching closed,35 create intents,7 pending,5 quota,3 stale held. No real external operations; 41 unrepresented still hold.

New exact three-tool asdf fixed source4 manifests/12 edits/24 supplied pages and independent same native12 new and20 prior-wire calls; exact selected values and complete byte edits/replan, old handler scopes unchanged. Seven CPM fixed captured source modes each SHA1/SHA256 exact local lifecycle, new ordinary repository relevant4 changed/11 unchanged including six regular non-target docs/source files and existing dirty state; previous exact fanout remains held for extra files. Prior independent actual SDK regenerated/frozen results retained separately; combined run fixed replay only. Multi-outgoing diamond SDK two attempts failed, bounded partial source and a future ordinary diagnostic plan retained in [its gap record](nuget-cpm-project-diamond-candidate.md); no native claim or relaxed conditions. Raw35 reports in [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-581e6ad6-*`.

Main unchanged. Hosted uv isolation and aggregate coverage unresolved, full acceptance not granted. Next generalized manual/stop source scope, CPM package-to-package dependency graph and asdf partial-roster native comparison in progress.

### 2027-01-01 05:51:41 UTC: ordinary candidate queue and four-lane observation

Remote main ref readback is exactly `44d079fadfeec917d9c573703fa219b9258e6ca0f5ce554c79f1db555503381f` (compare with main identical, ahead0/behind0). It was fast-forwarded at 2026-12-31 21:07:41.160 UTC. No main update since. The following are **observed extant branch heads** (connector comparison of branch name with expected SHA identical), not proof of a continuously measured wait or endorsement for main:

| Ordinary candidate | Exact remote SHA | CI | Main difference | Last timestamped test-job log UTC | Approx. elapsed from final log to observation |
|---|---|---|---|---|---|
| Oldest extant verified plain candidate, `agent/a-independent-ordinary-historical-coexistence` | `019bcfd2a2e65b82cbdd7a89d03d3587336d7c3799899f2918fb5281a7644974` | [311](https://github.com/mkusaka/renovo/actions/runs/53049557475), terminal success, 1894 Rust tests / 34 skips; Python922 | ahead111, behind0 | 2026-12-31 22:49:36.0942728 | 7h02m05s |
| Latest extant verified plain candidate, `agent/a-independent-ordinary-merge-closed-asdf-repo` | `ba0255b9468b0fb6303aff414222166e2e4088e1d3c5b8acb7da1c76810dc108` | [322](https://github.com/mkusaka/renovo/actions/runs/53090981125), terminal success, 1956 Rust tests / 34 skips; Python922 | ahead346, behind0 | 2027-01-01 05:06:09.5062297 | 45m31s |
| New plain candidate, `agent/a-independent-ordinary-manual-subset-packagegraph` | `55b677212ffb437a8ab9ebedd607c368aa45dd7912c1c27e995827cdde56c81c` | [323](https://github.com/mkusaka/renovo/actions/runs/53096912940), in progress at observation | ahead371, behind0 | not terminal | not applicable |

Connector exposes terminal success status but not exact workflow completion timestamp. The two exact timestamped test-job log endpoints are retained as the nearest available measured proxy (elapsed values are upper estimates, not invented completion timestamps). Previously recorded CI311 success observation is 22:49 UTC, CI322 05:15 UTC. The newest successful plain candidate is a descendant of the older (ahead235, behind0); oldest remains present and superseded for new integration, not an independent competing change to merge a second time. Earlier extant candidates ahead14 `f109ca484b5a4f263b9c0fd45fc53d2b105dfc41337a028abf15d12c39e73216` CI303 and ahead31 `471cb8dcb9a822d6609859c07e36961f226b66bc12fdea798c29ffc2234e9394` CI304 failed. CI306/307/309 failed the separate unfinished Bundler case (not in plain line); CI315 failed a portable resource file-path ordinary compile and was replaced by corrected source CI316. Do not treat these as eligible plain passes. The verification-only branches `ccf58826…` (CI308/Reference119 failed) and `cdf10c1a…` (CI310 ordinary success but Reference120 failed) contain a dedicated one-workflow change and are not main-bound or the oldest verified *plain* candidate. Separate performance integrated verification `e2344551…` CI312 passed ordinary CI but candidate is held for failed performance non-regression; not adopted.

**Why main remains held:** existing main Reference118 actually failed isolated uv preflight and line/function aggregate floors (82.83%/84.75%; required85% each). Dedicated prior Reference119 aggregate passed but exact hosted uv still failed before solver; newer Reference120 instrumented run failed before aggregate, so no current aggregate success. No new environment/privilege change or alternative was authorized for uv, owner decision pending. These are distinct from ordinary CI success and cannot be waived or overwritten. All current main acceptance requirements remain unchanged. A main-bound candidate must pass its applicable exact ordinary integration/CI and unchanged required Reference/coverage/isolated uv gates, with no unexplained results or unrelated unfinished feature; existing main red must be resolved separately and actual final main workflow/AC revalidation must be observed. Broader acceptance, live artifact/SCM operations and performance AC15 remain open independently. No main fast-forward on these red or pending required gates.

**Four-lane activity snapshot (only observed state; not a continuous utilization history):**

| Lane | Actual latest completed evidence | Current observed state at 05:51:41 UTC |
|---|---|---|
| Integration / A | Exact CI322 and full local ordinary replay exit0, immutable compressed/restored; docs saved. | Active heavy official exact `e0ee4388…` fmt/Clippy pass (3m24), doc compiling, then release/full fixed replay; candidate CI323 in progress. |
| Source/lifecycle / C | Exact generalized manual/stop source228/228, 37/37 ordinary Rust, independent24 native snapshots and stale3, strict Clippy; compressed artifact retained; actual direct transfer to E. | Four advanced ordinary dashboard source scopes prepared on separate source-only branch `55513b61…` descendants; ready, no heavy host execution until A finishes. |
| Artifact/provider / E | Actual CPM graph-preserving package-transitive source6+3 frozen, native20+legacy33, dual Git actual lifecycle and candidate frozen6, compressed artifact; actual direct transfer to Perf. | Separate ordinary graph-changing source fixture `d640dbe8…` prepared; fixed SDK-only gate waiting for assigned short slot after A/C. |
| Provider breadth / Perf | Actual asdf subsets24 source/36 edits/72 pages; 33/33 native ordinary, strict Clippy, compressed artifact; actual PyPI source15×2, source comparison passed after stdin harness-only correction. | Native PyPI exact single-pin ordinary candidate source-only `d02e6d3e…` prepared, waiting for heavy gate after A/C/E; further design only. |

Recorded handoffs are direct messages following actual gate exits; the rows labelled waiting are the observation at this timestamp, not estimated start/stop history or proof all four continuously use CPU. Heavy compilation is intentionally serialized for resource bounds while other lanes work on source-only evidence/design/implementation. No stopped independent task restarted and no gate/runner/CI configuration changed.

### 2027-01-01 06:11:26 UTC: latest ordinary queue update and manual-stop, asdf subsets, central package graph integration

Exact local `e0ee4388dc712c0da2fe5998e4218c538fa6899f34ac782881e67bc4c9bdee65`, remote `55b677212ffb437a8ab9ebedd607c368aa45dd7912c1c27e995827cdde56c81c`, tree `fd272d67e10988a9e7e70b4b36bb51ce7283aaf00f5f52a1208e46651382eaac`, ahead371/behind0 from unchanged main. Routine CI323 run53096912940 test164420859485 **terminal success**: actual Nextest1965/1965 (2 slow) +34 documented skips, Python922, existing ordinary worker11/11. Final timestamped job log 2027-01-01 06:06:33.8626864 UTC (workflow terminal status verified, precise completion timestamp unavailable); at 06:11:26 observation approximate last-log age4m52s. The earlier oldest plain CI311 remains extant, approximate age7h21m50s from last timestamped log. Main unchanged and hold reasons/conditions above unchanged. Preview archive `4468b56209907ce1042454e74f3b4056b633f521a5e1a30f9613b512b71ee64f`, native `04b64e5310c02213ea96a1e6ec623bf9cf00bafe54718f70be2fd45c4aa526df`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename.

Exact official local Rust1.101.0 fmt, strict all-target/all-feature Clippy3m24, doc0 (2m10 compile) and release5m41 pass. Normal private target cleanup425.9+434.1 MiB. New gzip archive SHA `1cb7251744afc68a81a778fe8453c1be30017ef87badf4820ab63f8405c5beb9` restored immutable SHA `674cc19f77d7a6c608ec4fd96d5d04b92310a8ff528f1879a84eacfa0b43b041`; new and preceding archive restored byte-identical, both temporary comparison copies removed only after exact pre/post digest and cmp verification. Exact full integrated ordinary wrapper **exit0** with all previously measured source/typed lifecycle/candidate/literal/metadata checks. New all-app manual/stop actual source79/38 represented/228 fixed conditions and native24 snapshots:31 manual ready31 no-request,21 pending holds,38 stop holds/38 absent,3 stale held, actual external operations zero. New additional asdf fixed source24 manifests/36 edits/72 mocked pages, native72 new and132 legacy commands, previous full three-tool and all earlier provider comparisons retained. Exact graph-preserving central package scope (schema2) both Git formats: 3 changed and 4 untouched, retained package constraints/Transitive rows exact, actual six independent candidate frozen restores repeated on integrated pinned SDK (all previous seven CPM captured modes unchanged).

A post-gate **script-only correction** `d36716b7`+`082152e1` separates explicit SDK-free retained-capture graph replay from the already measured actual SDK mode. Actual SDK path still requires explicit SDK and same archive/receipt constraints; fixed-capture mode cannot claim actual frozen and independently reproduced both exact target trees/changed sets on the same tested immutable binary. Existing Reference is SDK-free for this retained-capture comparison; no previous required ordinary stages or SDK actual fixture verification removed, no workflow runner/settings change. Corrected script descendant's own hosted gate pending subsequent grouped ordinary candidate. Raw42 reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-e0ee4388-*`, two fixed-mode reports apply to script-only correction. PyPI fixed source actual source15×2 preserved; native still pending.

Four-lane update at 06:11:26: A exact integrated ordinary gate just resolved, evidence and script-only followup saved; direct heavy slot handed to C for advanced ordinary dashboard source comparison. E package topology source draft awaits that actual short gate, then Perf exact supplied PyPI native gate awaits E. These are observed handoff/ready states, no assertion of recorded continuous idle durations. Main remains held for existing required Reference/uv/coverage and broader acceptance.

### 2027-01-01 07:06:27 UTC: integrated ordinary advanced dashboards, PyPI source project and central graph transition

Exact local `3f670f8d73aafe264d0f9e0a8d767d5ed5389e9ab1698ecc8d21b50ef6973c7c`, remote `197dc8efe8c0cf05861b2d1b1e967e5c11ff8477866f9a90ae5b8fa303300879`, tree `a96524b4de3538c2a053b1642fe4f9d8a51b1d984fb5355639f6ad00b981fb45`, ahead394/behind0 from unchanged main. Routine CI324 run53102318612 test164437829330 **terminal success**: hosted Nextest1974/1974 (1 slow) +34 documented skips, Python922, existing ordinary workers11/11. Last timestamped job log06:58:21.4532353 UTC, at observation approximate last-log age8m06s (exact workflow status time unavailable). Oldest extant plain CI311 remains observed earlier, approx8h16m51s from last job log; latest successful plain candidate now CI324. Main unresolved required gates above unchanged. Preview archive `3e3eeba33747f2635171cc27d9849ca87fb8b7db2f3fd67298a040831ebe4fb3`, native `c9f94d62899c8fbdb4f522fd88d6eddb41a3322c5c4c244832bac2305dfced6e`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename.

Same exact local official Rust1.101.0 fmt, all-target/all-feature strict Clippy3m25, doc0 (2m02 compile), release5m41 passed. Private compiler targets normal clean427.7+435.9MiB. New gzip SHA `48ed0dd6d7a09f7aa1ae2cdf510a23d70e8a1d8389c5679b6f6b7493dff76e6e`, decompressed/restored executable SHA `b987417367db5eb41c5551247f273ea670d67b4f41590df9e99ccb062bafb97d`. Three newly used restored comparison executables were removed after exact independent decompression cmp against their preserved archives. Existing archives/raw unchanged. User approved new compressed executables going forward in separate existing private temporary preservation dirs (no system settings change, capacity monitored).

Exact ordinary integrated restored-binary wrapper exit0. Prior source/literal/typed lifecycle, internal-check/rebase/stop/closed/priority and base dashboards, all previous supplied metadata source/native comparisons exact. New advanced ordinary dashboards fresh source/native four bodies exact,72 source branches/100 occurrences, represented36 pending7/closed4/quota5/existing20, synthetic unrepresented36 not actual branch conclusions (all-source unrepresented41); actual issue operations0. New PyPI fixed source15 full+compact, same-binary native42 full+42 compact commands and90 prior-wire+6 inventory commands, earliest upload and conditional yanking, three Python direct exact-pin forms; no live registry, worker or general PEP versioning claim. Nine fixed captured CPM modes each SHA1/SHA256 exact local lifecycle, new finite topology-changing selected Top/Middle/Deep→Alternate receipt graph bytes and exact 3 changed/4 unchanged; integrated explicit SDK-free capture both formats, prior independent six actual candidate frozen results retained. No general registry resolution claim. Raw46 reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-3f670f8d-*`.

Four-lane observation at 07:06:27: A exact CI/local wrapper accepted, docs saved, direct slot handed to E for non-CPM topology fixed SDK source-only gate. C advanced dashboard refresh source12 actual already passed, native ready following E short; Perf PyPI multi-pin actual source15/60 lookup/21 edits already measured, native ready after C. All actual prior failures and unresolved uv/reference/coverage held; no claim of continuous CPU activity, no stopped independent task resumed, main unchanged.

### 2027-01-01 08:06:57 UTC: advanced refresh, paired Python project pins and ordinary non-central graph transition integrated

Exact local `7a6367826500c585687a98fe0b8198ca34a7a8e1adfe2b203310a774bbc7bc28`, remote `d8266a84616d43d625a900266c028eceb0e2bb19e6c3ccd7e2125b4d5e5ae107`, tree `42d69a27fe7f16c5c505618c814aa111e9818fc8935abb565cdb8486f33141a0`, ahead416/behind0 from unchanged main. Routine CI325 run53108438554 test164456752473 **terminal success**: Nextest1981/1981 (1 slow) +34 documented skips, Python922, previous ordinary workers11/11. Last timestamped job log07:57:28.8763643 UTC; approx9m28s from final log at observation (exact workflow completion timestamp unavailable). Oldest earlier observed extant plain CI311 candidate remains approximately9h17m21s from last log; latest successful plain candidate now CI325. Main remains held by unchanged required gates, no release authority. Preview archive `29310eb551b6f144f929679cf0ce088ddab47724a375d4eec98a0461e0c47d28`, native `b07c562c712e6cae7859cecf60dc52c6800ee35873dfdb0384767e251704c9d5`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery interrupted72/restored/wrong-pin-refused/source-unchanged/no retry rename.

Same exact official local Rust1.101.0 fmt, all-target/all-feature strict Clippy3m29, doc0 (2m01 compile) and release5m52 passed. Normal own compiler cleanup428.5+437.0 MiB. New compressed executable preserved in separate approved existing temporary directory (not compiler target), SHA `341a4d7c15c0cc439bfd92832087679aaa616b3c0c04424792c0a69e56775478`, decompressed native SHA `cd79667c3c5514109e17e2cb72da12d314cecfc339e71ebc155ef5b5203faad9`. Restored candidate and two independently restored precedents exact SHA/cmp before/after, temporary copies only removed; prior archives/raw intact. Entire ordinary integrated fixed source/native wrapper exit0. Prior source/literal/candidate/controller/metadata, all nine CPM modes both Git formats fixed captured exact, new ordinary non-central finite topology source and native both formats exact two changed paths, unrelated committed/staged notes untouched; standalone exact old graph preserving mode remains held for changed archive topology and independent original fixed SDK frozen2 already verified separately. Integrated only retained source capture (no extra SDK execution).

Advanced ordinary source refresh fixed12 and native12 exact four unchanged/eight would update, six marker carries/two source dropped, old response unchanged, no issue operations or authorization. Paired PyPI full and compact fixed source re-observed15 files/60 lookups/21 ordered edits; native full60/compact60 and90 legacy commands, intermediate replan exact, earlier single/source inventory and other supply families unchanged. No live registry/worker/lock/general versions. Raw51 reports in [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-7a636782-*`. Draft/actual source-only npm packument evidence preserved but native not yet admitted.

Four-lane observation: A exact ordinary integration and CI complete, direct heavy slot now passed to E for fixed combined CPM ProjectReference+transitive package source comparison. C branch capacity source already observed318 gate rows/20 ordered ledgers, independent native ready after E short; Perf npm supplied packument actual source9 manifests/44 observations native ready after C. These are observed ready/handoff facts, not a continuous CPU usage claim. Main remains unchanged; do not conflate ordinary candidate queue with full acceptance.

### 2027-01-01 09:08:15 UTC: ordinary branch capacity, supplied npm packuments and combined central package graph integrated

Exact local `a1657f13d0030bc63492f9143e7f8c8a4a639d2c7b663bc0b7c708ca610d9b02`, remote `8adf8438aed44814614f1e89ec174a4f49c59427cee79c2e01b6f84a7fd0cdc6`, tree `e14760cccb15377e383643241084a94ff7c39a13c6f206206a734838de8a9b5e`, ahead434/behind0 from unchanged main. Routine CI326 run53114646958 test164476042475 terminal success: **1989/1989** Rust tests (2 slow), 34 documented skips; Python922, existing ordinary workers11/11. Last timestamped test job log `2027-01-01T08:58:46.3634531Z`, approximate last-log age9m29s at observation (exact workflow completion timestamp not exposed). Oldest extant successful plain candidate CI311 `019bcfd2a2e65b82cbdd7a89d03d3587336d7c3799899f2918fb5281a7644974` branch readback identical, ahead111/behind0, last log `2026-12-31T22:49:36.0942728Z`, approximate age10h18m39s. Oldest is an ancestor of later candidates, not an independent duplicate merge. Main readback identical `44d079fadfeec917d9c573703fa219b9258e6ca0f5ce554c79f1db555503381f`; older replaced/red/verification-only candidates and blockers/exact release conditions remain as distinguished above. Latest preview archive `59f2a22484360dcab035dfad1f9cd094e7bbc4794784b4142123164c0ce6edc0`, native `d08b7231f9451b3fc065c6dc07c25a196d51d8616e28fc3c5fa28869c697d1a7`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery exit72/restored/source-unchanged/wrong-pin-refused/no retry rename.

Same exact local Rust1.101.0 fmt/strict all-target/all-feature Clippy3m35/doc0 (2m16 compile)/release5m45 PASS. Normal private compiler clean430.1+438.5MiB. New gzip archive SHA `1d91b5c3f1a91cbc3a11b6820a6e181d5662d4ff98285240cc8042f27cb97675` expanded executable SHA `84762ca786ee4d84316c7d5fbfdba89b2159cfc71b28b203bd620c6769c078b6`; independently restored and cmp before clean, expanded digest identical after, prior three archives independently restored and exact pre/post checks. Temporary restored copies only removed, all prior archives/raw kept. Entire ordinary fixed-source/native comparison wrapper **exit0**. Raw57 comparison logs under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-a1657f13-*`; compiler logs and wrapper retained in original private scratch.

New branch capacity ordinary source explicit roster79/38, 20 ledgers/318 fixed source gate rows, ESLint branch/pr/hr0/0/0 and Pi10/10/2, member inherited limit null observed 168. Native20 exact snapshots and 6 legacy unconstrained outputs, create67 (40 existing branches, 27 new branch reservations only), pending26/branch-limit19/PR-quota12. No actual external branch operation. New supplied npm packument fixed source44 reads across 9 manifests/11 direct exact declarations; archived and compact native output/edits/replan, old-wire424 pairs unchanged, latest/deprecation/millisecond age differences measured, no live registry, general range/lock/branch authorization or pending display claim. Combined central project-reference and package topology separately actual pinned SDK 6 old/new +3 independently frozen; ordinary native actual dual Git 3 changed/4 untouched, 6 candidate frozen, one-edge package graph exact role order, finite attested archive resolution, prior modes unchanged. Integrated both exact retained-capture replays only (no new SDK activity); arbitrary resolver/multiple outgoing references remain held.

Four-lane observation: A exact current integration and hosted ordinary CI resolved, evidence saved, native slot directly handed to C for exact opt-in Pi nodenv source intent (three fixed source conditions passed; not the separate 24.22.3 local artifact). Perf npm extended five manifests/24 declarations and 96 fixed source observations passed after one wrapper-only name correction; native ready following C. E grouped package transaction source-only ready, actual SDK run pending after Perf. This is observed handoff/readiness, not a continuous CPU usage assertion. Required full Reference/coverage/UV and independent performance holds unchanged; no stopped task resumed, no main merge.

### 2027-01-01 09:55:11 UTC: singleton Node ordinary intent and wider direct npm owner integration

Exact local `eae4d2e68c10d8e55784d986e71e34b041364944adebd47abe318190204b7c36`, remote `b4ad1de4f1d9ec75cd801c8393a8d6195dc69231aa49bfdc108ee2f0fb3b27e2`, tree `a184e74da86c1a177472c572d7076301f86c3235fead7c96bd2db41767418c6c`, ordinary candidate ahead447/behind0 from unchanged main. CI327 run53119443785 test164491165623 terminal success: Rust **1992/1992** (3 slow), 34 documented skips, Python922, ordinary workers11/11. Last timestamped test job log `2027-01-01T09:44:49.6611757Z`, approximate last-log age10m21s at observation; oldest earlier extant successful plain candidate CI311 unchanged from preceding verified observation, approximate age11h05m35s. Exact completion timestamps unavailable; these are last-log-derived ages, not measured workflow completion times. Main still held by unchanged full required gate conditions; prior red/replaced/probe cases remain distinct. Preview archive `0ee7e70b3761af23c9c2676033436d43267e309ff8287420c61f9bf9133f661b`, native `49126734e06905148389d3910c88d78af504553757c66248ef4b776a2e4efe9c`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery interrupted72/restored/wrong-pin-refused/source-unchanged/no retry rename.

Exact official local Rust1.101.0 fmt, strict Clippy all-target/all-feature3m21, doc0 (2m02 compile), release5m34 PASS. Normal own compiler clean430.4+438.9MiB. New archive `2e8d582cd0069c9de6da5edde1e4fb0d681be924a2f6eb6383c94dadb70f0827`, independently expanded executable `f9ea13130965a5785260e1c245addaa511973caa47d82a052adf7be89ba085da`, cmp/digest before and after cleanup exact. Four separately restored preceding executable baselines verified exact before/after and restored scratch copies only removed. Entire fixed ordinary source/native comparison wrapper exit0. Raw60 reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-eae4d2e6-*`, compiler logs and wrapper kept private scratch. 

Three exact singleton original Pi ordinary Node groups admitted only explicit opt-in, source3/native10 with default hold/opt-in create/quota hold and stale source hold; old app roster and wire unchanged. No equivalence to independent actual Node24.22.3 one-file artifact, no runtime/remote operation. New fixed source npm owners5 manifests/24 exact declarations/96 mocked reads across full and compact, 15 edits and 11 intermediate prefixes exact, no ready remaining, three age holds. Native58 targeted tests and1073 CLI calls independently passed, prior 499 stdout-equivalent pairs; extended exact native receipt re-observed in current integrated wrapper along with old 1–2 and all preceding provider comparisons. No general npm range/registry/lock authority claim. Actual grouped central NuGet source only (six old/new +3 frozen, four paths changed, three project files unchanged), native implementation not yet admitted.

Four-lane observation: A exact CI and integrated wrappers resolved, evidence saved, slot handed to C fixed ordinary pure Actions source10 (production draft not admitted), then Perf scoped ordinary npm actual source short, then E grouped native candidate. These are observation/handoff states rather than a claim of constant CPU work. Main unchanged; required remaining gates and approved hold boundaries unchanged.

### 2027-01-01 09:57:47 UTC: main-bound ordinary blocker separation (priority review)

The latest plain candidate CI327 is an ordinary success, not a main authorization. Main/readback and both oldest/latest candidate branch refs were rechecked identical to their recorded SHAs. The previous ordinary compile and fixture portability failure (CI315) is already replaced by verified CI316+; the incomplete Bundler candidate remains outside the plain ancestry. Latest exact official local checks and 60 fixed ordinary replay reports are green, including the new ordinary accepted paths. There is **no presently observed failing ordinary functional assertion in the plain candidate** that independently explains the main hold.

The existing hosted Reference120 coverage job (run53046193461 / job164257326301) was re-read, not re-executed. It reports failure in the existing sandbox inspection ledger test with `Unavailable`, 607 passed/1 failed/13 ignored, exit before aggregation; no current line/function/region result. That is outside the ordinary feature work delegated here and is not a source compatibility failure. Existing Reference119 aggregate success is confined to its exact earlier source; it subsequently stopped at hosted isolated uv preflight with namespace unavailable. Existing Reference118 main still has both coverage floor and isolated uv failures. Neither can be made green by the ordinary test count, by selectively running only a coverage subset, by changing the threshold or by relaxing/provisioning the isolated environment. No stopped investigation, security-related rerun, alternate privilege path, settings, or gate change was performed.

Ordinary gate status review: normal CI workflow unchanged from main, and the applicable Reference candidate changes relative to main are only two previously registered additional ordinary comparison/recovery invocations (no removed workflow command, threshold, permission, runner or concurrency changes); reference wrapper adds existing measured ordinary comparisons. These are not a bypass, and the future complete exact hosted gate must still run in the approved conditions. The ordinary integrated local replay, exact immutable release, routine CI and prior bounded artifact source/receipt evidence are preserved separately. Full supported-manager parity, unrepresented source groups, unresolved SDK/worker/remote operations, and performance acceptance are still independent outstanding scope. Ordinary feature lanes continue while main waits; the next decision is the pre-existing required gate and isolation blocker authorization/availability, not another ordinary candidate branch rename or incremental CI pass. Any subsequently observed ordinary functional failure will be pinpointed and corrected in scope without altering required checks.

### 2027-01-01 10:54:22 UTC: pure Action ordinary source intent, scoped npm and grouped central dependency transaction integrated

Exact local `16c2f0e32020ebec44da3778bc4387e9e70cf60ec2518c03f36575b1e76fea30`, remote `9af46256a200e246942fb87ebb84302819259c731f411e89f6ac949ae4bb31d5`, tree `c6b0e06dd469ed91096617578dfe1ad12b4526b34dfbe1bc05b9fd8f38e21fb3`, ahead464/behind0 from recorded unchanged main. CI328 run53125481926 test164510044032 terminal success **1999/1999 Rust** (8 slow), 34 documented skips, Python922, ordinary workers11/11. Last timestamped test job log `2027-01-01T10:43:38.5879920Z`, approximate age10m43s at observation. Oldest earlier verified extant plain CI311 approximate age12h04m46s from last test-job log; exact completion timestamps unavailable. Latest preview archive `0d530fd940eaa8582d2c0dbde5b0e5310fe11c66d042ddc3daca622f11c16583`, native `98fbb8c05aceff4ce21e43947f1091bf82ef4d46ef248cf199cda946e3b368ab`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery interrupted72/restored/source unchanged/wrong-pin refused/no retry rename. Main remains held by unchanged pre-existing required Reference/coverage/isolation and acceptance conditions, not an ordinary comparison failure.

Same exact local Rust1.101.0 fmt, strict Clippy all targets/features3m25, doc0 (2m14 compile), release5m41 pass. Normal own clean431.8+440.5MiB. New immutable gzip `f14a9d8696a40bfa9ddf5dee429497d4fd88e69363cd6a287de7dcb3158b0433`, expanded executable SHA `3c193c0ae7e66e72133778beb6c21cc224723032aa05d4dffbbab75a491f0568`; independent restore/cmp and postcleanup hash exact. Five older baseline archives restored individually and pre/post identical, only new restored scratch removed. Full ordinary integrated wrapper exit0. 65 exact raw reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-16c2f0e3-*`, compiler logs and wrapper preserved separately.

Pure Actions fixed 10 groups/24 occurrences, 8 ready/2 pending, exact source read-only ordinary intent and native10 comparisons; tag/digest/ordinal/bytes retained, no actual workflow execution or remote operation. Earlier comparator row-order harness failed and corrected to canonical report order without changing source quota rank or production; latest normal integrated run green. Scoped exact npm source48 mocked reads over seven manifests/12 owner declarations, 6 edits/three fresh holds and zero ready, old 44/96 raw captures identical. Source package URL scope-encoding and direct selection measured; native60 ordinary/1233 CLI commands and593 previous stdout pairs independently green. No live registry, lock or broad range authority. Grouped central finite ordinary package transaction actual6 old/new locks+3 frozen, selected two direct packages, four changed paths/three untouched manifests, old+target archive receipt union, reversed input order exact. Both Git formats actual native, six independently candidate frozen SDK restores, previous single/combined/local scopes unchanged; integrated fixed captured both formats only, no extra SDK run. Structural2–8 group bound, actual2 measured; ambiguous/global resolver and unknown scopes remain held.

Four-lane observation: A integrated CI and exact ordinary wrapper complete, direct slot to E for independent fixed noncentral grouped source SDK short, C mixed original ordinary pin source3 ready, Perf supplied npm range source-only 11 manifests prepared, all actual followup gates separate and scheduled serial heavy. No continuous CPU use claim and no stopped investigation resumed.

### 2027-01-01 11:58:20 UTC: ordinary mixed pin source intent, unlocked npm ranges and noncentral package group integration

Exact local `e89880061a940c039889f937c4c72380e2de97f72720f63843386fb452264fca`, remote `2114273988d6a22e2a9996532effaf9f54f5e5b2c8da556e9bf859370747691a`, tree `5e629fc57dbe8cdd466b45cceb293b3199e6332d79644f1ee8bf0e98a1e5d18b`, ahead481/behind0 from recorded main. CI329 run53132067256 test164530646558 terminal success **2007/2007 Rust** (1 slow), 34 documented skips; Python922, ordinary workers11/11. Last timestamped test job log `2027-01-01T11:42:28.1332215Z`, approximate latest age15m52s at observation; oldest extant ordinary CI311 approximate age13h08m44s from last log. Exact workflow completion timestamp not exposed. Main unchanged; required Reference/coverage/isolated uv gates and acceptance conditions remain unresolved as triaged above, no ordinary CI shortcut. Preview archive `0f4548ee851ffa2d40e10c7b84da3adf4175ad7140ed320276d446559ec10a78`, native `cf45b1f63e6144a95fc0aba55df974a5b6294c82cfff455f4a4a744b835d434f`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery exit72/restored/wrong-pin-refused/source-unchanged/no retry rename.

Same exact local Rust1.101.0 fmt, strict Clippy all targets/features3m43, doc0 (2m11 compile), release5m52 pass. Normal own compiler clean432.5+440.4MiB. New separately preserved gzip `603aa9db321047d9f78f229442842cc347d79ca85cc8e877d5061dd573571279`, expanded executable `9ee60521ca860a291268a064d8f90089c44b10f10a9c185fa0c78a9aebcb9e07`, independent restore/cmp and post-clean SHA exact. Six separately restored preceding executable baselines pre/post identical; only restored scratch removed. Entire ordinary integrated fixed source/native wrapper exit0; 70 raw reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-e8988006-*`, compiler logs and wrapper retained separately.

Original mixed npm/Action ordinary intent three exact groups/30 ordered source occurrences, fixed source3/native3 and independent 43 ordinary; synthetic source digest distinctly not actual separately measured local mixed artifact, existing wire unchanged, no actual workflow execution/remote. npm finite unlocked exact caret/tilde source92 mocked reads across11 manifests/23 declarations,18 edits,11 intermediate states, old188 source observations identical, current/target raw release versus rendered floor separated, two fresh age holds, no ready. Independent63 normal tests and1459 CLI calls,677 legacy stdout pairs exact; no general range, lock or transport. Standalone noncentral group source actual2 old/new +2 frozen, two changed files, two selected direct updates (one topology-changing), exact remaining source and dirty/staged unrelated notes, order independence. Both Git formats separately actual candidate frozen2 and fixed replay, all predecessor modes unchanged; integrated fixed captured both only. Structural2–8, actual2 measured.

Four-lane observation: A current integrated gate and CI completed, direct to E inherited/custom lock path fixed SDK source short; C original packageManager singleton four ordinary conditions prepared; Perf optional dependency and inert metadata fixed source eight manifests prepared. No constant CPU claim. Workspace free approx53MiB remains (source/evidence Git storage); approved dedicated temporary compiler volume has multi-GiB free. Prior large shared compiler directory ownership was not established, untouched; all evidence and archives retained. Monitor new source/evidence sizes, no unrelated cleanup, settings or gate change.

### 2027-01-01 13:06:45 UTC: ordinary packageManager intent, inherited/custom lock topology and optional npm owners integrated

Exact local `83a3883091926313238c7b7e8f4baea80c7497f246bd55814a28d14c5e229b98`, remote `b92e0e481f7704c6c04bf1813a8654cd2ce180adfe3e068a64d2e4257819dbc1`, tree `a4a5e4041a08394f00ae5f1b5ac4c00f066aa1428b16039e6d91a12ef7e09c92`, ahead498/behind0 from recorded main. CI330 run53139377596 test164553411713 terminal success **2014/2014 Rust** (3 slow), 34 documented skips; Python922 and ordinary workers11/11. Last timestamped test job log `2027-01-01T12:54:05.4261683Z`, approximate age12m40s; oldest previously verified extant plain CI311 approximately14h17m09s from last test-job log. Exact workflow completion timestamps unavailable. Main unchanged; previous required Reference/coverage/isolated uv failures and release/acceptance conditions remain the hold, not new ordinary failure. Preview archive `9d1c25efd9aab3411e6788cdd992537d12e48d6127f96809afb638095649c556`, native `aa1a53db7a370f836af8486fb190f66704b22327600a640d3d79c5e1d861f93c`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovered exit72/source unchanged/wrong pin refused/no retry rename.

Exact local Rust1.101.0 fmt, strict Clippy all targets/features3m45, doc0 (2m11 compile), release6m16 PASS. New own compiler cleanup and release cleanup442.2MiB. Separately preserved immutable gzip `2e12db93e0ffdd0e11dfc174504059108c212d8965f035bc8579028b34a4327b`, expanded executable `d3104270a387f30d68e98ab0f4a31653b6cce072d615c9c0f878bbfcfedec2cc`; restored cmp and post-clean SHA exact. Seven preceding baselines individually restored and pre/post hashes identical; only restored scratch removed. Entire ordinary fixed source/native wrapper exit0. 75 raw reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-83a38830-*`, compiler logs and wrapper retained separately.

Four original Pi packageManager ordinary pnpm groups exact fixed source/native4, three ready/one pending, opt-in ordinary priority/quota/merge intent only; real tool execution, lock and artifact not inferred, old wire preserved. Optional npm supplied raw source64 reads, eight manifests/16 declarations,14 edits and seven intermediate states, two fresh age holds, no ready; original four source captures280 reads byte identical. Native65 ordinary/1687 CLI,805 preceding stdout pairs exact; inert metadata/script text preserved but not executed, no general registry or lock authority. Static inherited/custom ordinary NuGet topology actual source four generated old/new+four frozen, explicit custom path and nearest static props path observed. Native dual Git formats for both paths independently observed four candidate frozen; two changed files each, props and unrelated notes unchanged, exact finite package graph. Integrated fixed captured both formats only; default and grouped modes unchanged, arbitrary import/condition/resolver held.

Four-lane observed state: A integration and hosted normal CI resolved, direct to E for fixed ordinary Go MVS transitive source candidate using existing pinned Go SDK and inert local file proxy only; C regular source dependency version4 fixture ready; Perf Deno ordinary import fixed source-only ready. No live solver/runtime/remote authorization from those drafts; source result precedes native admission. Workspace free around47MiB and separate approved compiler storage monitored; no presently unsupported cleanup or changes to existing artifacts.

### 2027-01-01 14:13:22 UTC: ordinary regex source intent, finite Go MVS and exact Deno npm imports integrated

Exact local `bf183acb62faef78806040ca2377577d689db2ec850ae3e40b1efae5552f3439`, remote `40f7da8459e502799f9c51f7777659747ce6431b9f70aa37aecf0af2848b8c9a`, tree `dc14e4d81818f79cf8e832a8b4c5ebc0c4dc159c700050cf51e430e67ebd82e9`, ahead515/behind0 from recorded main. CI331 run53147005397 test164577410758 terminal success **2022/2022 Rust** (7 slow), 34 documented skips, Python922, ordinary workers11/11. Last timestamped test-job log `2027-01-01T14:03:37.4749385Z`, approximate age9m45s; oldest earlier extant verified CI311 approximate age15h23m46s from last log. Exact workflow completion time unavailable. Main still held by previous required Reference/coverage/isolated uv failures and unchanged acceptance conditions, not ordinary CI failure. Preview archive `a9c1357296cbd42ee9cf27d990fdc9936fb5e090c630e100dd3f5c7bc8c6e5a4`, native `2e3d8c360e7a1e92d9f9ed8afb65686a1a7804f6730d2d1dea300277cd5567ad`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery interrupted72/restored/source unchanged/wrong pin refused/no retry rename.

Exact local Rust1.101.0 fmt, strict Clippy all targets/features3m46, doc0 (2m14 compile), release5m55 pass. New independently restored gzip `457579de94eeab3edad2c0f34b28a7172cb3d0c98d392cc3279cad99c1e041f2`, expanded executable `ccbf427e5169e371f2a650223acd2d457cd5361367d2b4cd15836071b0a96eb4`, cmp and pre/post SHA equal. Eight previously preserved baseline archives individually restored and pre/post exact, only temporary restored copies removed. Normal own release compiler cleanup442.6MiB, no historical artifact deletion. Full ordinary fixed source/native wrapper exit0. 80 exact raw reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-bf183acb-*`, compiler logs and wrapper retained separately.

Original fixed regex ordinary dependency update four source/native observations, three ready/one pending, exact literal version identity, independent45 normal tests, old wire unchanged; no actual tool/workflow/runtime/remote operation. Finite Go MVS actual existing fixed SDK1.27.5 offline local file proxy, selected two direct roots plus indirect Middle, old six checksum rows retained/four new exact directory and mod hashes, independently frozen metadata-only candidate both Git formats, existing leaf actual repeated and unchanged. Integrated fixed captured both only, no Go runtime/build/test or live registry, full arbitrary MVS and workspace not claimed. Deno exact root npm imports8 manifests/12 declarations, fixed source48 in-memory lookups, nine edits/six changed, three intermediate states, fresh3 age holds/zero remaining ready, prior344 raw lookups identical. Native67 ordinary/1869 CLI and905 prior stdout pairs exact. No real Deno runtime, lock, JSR or broad imports/registry authority.

Four-lane observation: A exact ordinary integrated gate/CI resolved, direct to E Go multi-level fixed source short, C ordinary mixed npm+Node source2 ready; Perf fixed multi-file npm ordinary source9 prepared for same metadata test constraints. No constant CPU claim. Workspace free about41MiB remains, separate temporary compiler storage monitored and all old sources/binaries/raw preserved. The earlier main blocker triage remains unchanged; no stopped work resumed.

### 2027-01-01 15:24:35 UTC: ordinary mixed Node application, two-level Go dependency graph and independent npm file ownership integrated

Exact local `cf88638947a092cffba193cc9b08d96aca1eddae526e435029e882f32c45a0f7`, remote `cdd7f392c46e76a1da728cea1849d7f79e4fe4decbb0c15db829286a843e0acb`, tree `224caef79888f4452f9aa0079b4a6a504071ca14c8b1d574ef65ac98cfe8f999`, ahead533/behind0 from unchanged main. CI332 run53154613612 test164601305554 terminal success **2030/2030 Rust** (1 slow), 34 documented skips, Python922, ordinary workers11/11. Last timestamped test-job log `2027-01-01T15:08:26.8465917Z`, approximate latest age16m08s; oldest verified extant plain CI311 age16h34m59s from last log. Both candidate refs and main `44d079fadfeec917d9c573703fa219b9258e6ca0f5ce554c79f1db555503381f` rechecked identical; exact CI completion timestamps unavailable. Prior required Reference, aggregate coverage and isolated uv remain unresolved, no main advance. Preview archive `c8f72466cdc12932098542995163d3429773ce11fc27016f12df180a29947205`, native `1a3722c54aad7acc332a4aa3a44ccc5c2c42175c71d5ad135811632149dd887c`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery exit72/restored/source unchanged/wrong pin refused/no retry rename.

Exact local Rust1.101.0 fmt, all-target/all-feature strict Clippy3m45, doc0 (2m23 compile), release6m17 PASS. Private compiler cleanup435.3+445.1MiB. New preserved immutable gzip `f71a8ead45d941fda25731e74051335a423535ca28fc04f7530fae00c4db6f75`, expanded executable `b05909f3a1a348f43384305e1336d3a9d88200a6742573b53dcf1883659bb641`, independent restore/cmp and post-clean SHA exact. Nine previous baselines individually restored and pre/post SHA exact, only own restored scratch removed. Entire fixed ordinary integrated wrapper exit0. Raw85 reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-cf886389-*`, compiler logs and wrapper kept in original scratch.

Exact original mixed application/Node source two groups/eight retained occurrences; source2/native4 actual, changed group membership transition and stale prior group hold, prior ordinary wire unchanged; no artifact/lock/runtime/remote action. Fixed Go SDK1.27.5 multilevel source two old/new and one exact repeated metadata-only capture, two direct roots plus two indirect levels, old eight checksum rows retained and six added exact, seven archive tuples. Both Git formats actual native and two candidate metadata repeat, previous one-level and leaf exact; first independent comparator fixture omitted Deep lookup and correction retained without production change. Integrated two fixed-capture replays only, no general graph solver/runtime/build. npm independent 2–3 manifest fixed source actual96 reads,9 snapshots/21 files/24 declarations,18 edits/16 files changed, fresh3 pending/zero ready; previous392 source observations identical. Native69 normal/2321 CLI and1051 prior stdout pairs actual; supplied shared package metadata selects separately per declaration and file. No lock/workspace/transport or remote stages authorized.

Four-lane observation at checkpoint: A exact normal CI and whole ordinary fixed replay complete, handed to E for finite Cargo transitive fixed offline source only, C remaining ordinary 5 groups/25 occurrences source-only ready, Perf Cargo sparse literal metadata source-only fixture ready. Separate future native gates after actual source evidence. Ordinary working storage approx34MiB available, dedicated temporary compiler volume multi-GiB; prior shared artifacts untouched. No gate change, no stopped work restarted, no continuous host utilization claim.

### 2027-01-01 16:36:39 UTC: remaining fixed ordinary source scope, Cargo transitive artifact and sparse release metadata integrated

Exact local `ceda271061047cac120d04190caf2ec2bbf95252e49536090f2e8359fbbc3fb2`, remote `ef961b003c0b3166f5fa0e7dbeba8b2aa2f5447a505af00f023b6574160744aa`, tree `9784b7217b2dc2b3d3baea08090d7839d4dd247b21c073ae5f5dc57a73ca3e38`, ahead554/behind0 from recorded main. CI333 run53163330154 test164628647573 terminal success **2036/2036 Rust** (8 slow), 34 documented skips; Python922, ordinary workers11/11. Last timestamped test-job log `2027-01-01T16:24:09.0561282Z`, approximate latest age12m30s, oldest previously verified extant plain CI311 approximate age17h47m03s from last log; exact completion timestamp not exposed. Main unchanged, required Reference/coverage/isolated uv unresolved and acceptance unchanged. Preview archive `3fc5f14d0a26fe840e3f132f0d552730b0231083af270b2440d30904acbacae3`, native `b94297e06e2f8aba9e90c85cab4b635670e17924f2861a6a2e929b5beb743388`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery exit72/restored/source unchanged/wrong pin refused/no retry rename.

Same exact local Rust1.101.0 fmt, strict all-target/all-feature Clippy4m07, doc0 (2m22 compile), release6m41 PASS. New immutable gzip `2f91725c4531dab19260d3d800f31b14bed3429cc4c586181a4a559731569583`, expanded executable `bc1349704cb60871e63474080d3d996770bd848c446157bd0988a2472c72fce7`, independent restore/cmp, post-clean SHA exact. Ten prior baselines restored and measured pre/post SHA exact, only own restored copies removed; own release compiler cleanup448.1MiB. All integrated fixed ordinary source/native comparisons exit0. Raw90 reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-ceda2710-*`.

Remaining ordinary fixed five original source groups/25 occurrences (4 ready/1 pending), source5/native6 and normal47; opt-in, exact occurrence and literal data, Docker tag/digest distinct and real artifact/worker false. Together with measured earlier narrow lanes 69/79 source branch records and155/168 retained occurrences have individually tested ordinary intent; combined all opt-ins still a separate actual pending check. Unsupported10/13 explicit maintenance/replacement/common source literal failure, no worker/runtime/remote or artifact claim.

Cargo exact finite direct/transitive pair actual fixed offline SDK1.101.0 old/new2 + repeat1, stale hold1; four v4 lock rows, parent+child exact update and independent retained keep, same graph edges, five archive tuples. Native dual Git formats actual exact local pair and recovery, independently measured frozen candidate, previous lock-only paths preserved. Integrated fixed captured two formats only, no new SDK execution. Supplied Cargo sparse fixed source12/96 mocked reads,6 edits, two age holds, prior API and old label wire preserved; initial source guard slash mismatch corrected without changing input/criteria. Native78 ordinary,2663 CLI and1300 previous pair equivalence; exact/bare single root and finite archived sparse metadata/yanking/date only, no actual Cargo resolver/lock/live transport/MSRV inference. Generated capability ledger nested links corrected with documentation only.

Storage decision: individual stopped own C dependency compiler outputs were identified by locked dependency source/depinfo/fingerprint, regular inode nlink1 and hash, active process path absent. Exactly242 .rlib/.rmeta individually rechecked then unlinked; 171.38MiB reclaimed, workspace free 31MiB→~202MiB. All unknown .so, source, raw, archived binaries, provenance, Git and other owners untouched. [Reclamation documentation and manifest](old-c-generated-dependency-cache-reclamation.md) retain evidence, manifest SHA `0dc156b5e6b0e3cf814bab2f4f11672993fe469cbd97978abe05befb1d76bd46`. No new filesystem/mount/CI settings. Current free approx198MiB; continue monitoring.

Four-lane observed state: A exact integrated/normal CI resolved; direct to E fixed ordinary Cargo topology replacement source short, C full combined existing 69/155 fixed ordinary source comparison prepared, Perf HTML cdnjs fixed ordinary source-only prepared. These are handoff/readiness observations, not uninterrupted CPU utilization, no stopped work resumed.

### 2027-01-01 17:51:37 UTC: combined original ordinary source roster, Cargo topology and HTML cdnjs integration

Exact local `cffdf5d2292d4f813711958d3fa057a328b021a42292d5cb7a15a5d0835657c7`, remote `af61759748fd71a3a2fdf6dc3fdb7caf6d006d758cfada0c9bb1c473fbffa7c7`, tree `cdaf2b1382a609656651a04c99aae4a18ae680c8ca9157422b70da9f56904537`, ahead571/behind0 from recorded main. CI334 run53171950797 test164655899426 terminal success **2041/2041 Rust** (1 slow), 34 documented skips, Python922, ordinary workers11/11. Last timestamped test-job log `2027-01-01T17:35:01.0008500Z`, approximate latest age16m36s; oldest earlier verified extant CI311 approximate age19h02m01s from last log. Exact completion timestamp unavailable. Main remains held by unchanged required Reference/aggregate coverage/isolated uv and acceptance conditions, not ordinary CI. Preview archive `2156c1a94023cfef29d5a410f6cb5a0e6ec208d985780f9ac289ce35e8957b14`, native `78794ae1ced431ed8ec997c5ca64d8e95bde9ae8a81f460872ce4da36027eaee`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual recovery interrupted72/restored/source unchanged/wrong pin refused/no retry rename.

Same exact local official Rust1.101.0 fmt, strict Clippy all targets/features4m06, doc0 (2m33 compile), release7m12 PASS. Own compiler cleanup439.0+448.7MiB. New independent gzip `257ab3eb801bd4708b0be4d22bc39f47f2dc1ec4ef2b5219f2a6799f0a98fd81`, expanded executable `cc54ffb203904ee551dd648b4da4941c5580a684e5fcddba158bb8fadcb723aa`, independent restore/cmp and post-clean digest exact. Eleven preceding baselines separately restored and pre/post hashes identical; only own restored scratch removed. Entire integrated ordinary source/native wrapper exit0. Raw95 reports in [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-cffdf5d2-*`.

All earlier exact original ordinary opt-ins now independently measured **together**: fixed source69/155 known (57 ready12 pending), native16 snapshots/210 ordered decision rows (72 create intent/38 hold checks/100 quota hold), six explicit vs automatic source-ranked identical. The 10/13 unsupported records still exact (maintenance6/9,replacement3/3,common Docker failed literal1/1), no production change for aggregate, 48 ordinary native lane tests, source/branch quotas true only within fixed admitted rows; actual artifacts/workers/remote false. Cargo finite topology replacement actual old/new fixed offline lock2 +repeat and stale hold, exact parent edge swap from child to replacement, old remove/new add, independent keep unchanged. Native dual Git formats actual frozen candidate and typed pair/recovery, previous graph-preserving and reviewed lock-only all pass; integrated fixed capture both only. Ordinary HTML cdnjs fixed d3-force asset source8/16 mocked lookups, six edits/two unchanged, all fresh no-op; native93 ordinary and2803 command calls, old29+1360 stdout pairs identical. Explicit supplied single script/preload edit and exact asset key only; SRI, asset existence, actual JS execution/live transport not inferred; old general provider and publication authority unchanged.

Four-lane observation: A exact normal CI plus integrated wrapper complete, E fixed ordinary Cargo grouped shared-child source short, C extension31 known ordinary closed/manual/stop fixed source conditions ready, Perf ordinary npm exact alias fixed source-only ready. Workspace free ~191MiB after safe prior individual compiler cleanup, all previous artifacts/evidence retained; no new settings. No stopped work resumed.

### 2027-01-01 18:22 UTC: continuation and engineering scope checkpoint

The current direction remains continuous ordinary implementation, independent validation and integration. The existing [engineering acceptance scope](acceptance.md#scope) already excludes external human-only publication or provisioning (including Homebrew tap publication, identity approval and external deployment). These are not counted as passes, and the supported automated distribution/recovery checks remain in scope. No required gate, coverage threshold, isolation setting, authorization or stopped investigation has changed.

At this observation the previous fully verified plain integration remains CI334 (`af61759748fd71a3a2fdf6dc3fdb7caf6d006d758cfada0c9bb1c473fbffa7c7`) and recorded main remains `44d079fadfeec917d9c573703fa219b9258e6ca0f5ce554c79f1db555503381f`. The latest local candidate `e1d613e830f4fb851ddd568e5e151ceb8871ec7cbb0dd023e7ca9f9742a6a559` has independent C extension31 ordinary history/label and E two-parent Cargo shared-child grouped evidence registered; its integrated gate has not yet run. Perf ordinary npm alias native comparison is in progress. C next combined known69 dashboard/refresh source-only draft is held for the next allocated ordinary source slot; E next ordinary Cargo shared-child range source-only preparation may proceed. No constant CPU utilization claim; heavy validation remains serialized, with four work lanes. The previous mandatory hosted result and coverage hold remain distinct from normal success and the external-human scope exclusion.

### 2027-01-01 19:05 UTC: history, grouped Cargo and npm aliases ordinary local integration; documentation synchronization correction

Exact integrated source `5313b8c4a8a0484f5cc5b137d116a9dad50d42ae605061827f3a412af1bfe068`, remote `52f11192c6f9d5b37c6b42fe2ab13c5f9047389da003910d57187ed16b9229f0`, tree `5d8af787a75aa83ead9031459e116c8c32df2ba5a5082c23469b31b96f09a7c1`, ahead589/behind0. CI335 job164684684158 ran **2045/2045 Rust**, 34 skips, then Python922 had one failure: generated provider capability report differed from its tracked documentation (Cargo grouped and npm alias textual additions). This candidate is not overall normal-CI-green. Corrected only the generator prose, not its report comparison or expected report: local `2be7465e144587e3d6ba2ffa6cf655ab4ab70630a75bf5be713fd24335340874`; exact production `src` tree unchanged `1f0b58803b637d4a701991077cb00f83704afe8ff22452d24f37cff12453cc1e`; direct generated comparison and 3/3 existing capability tests pass. Corrected candidate will receive the unchanged ordinary hosted workflow. No required or security-related retries.

Exact 5313b8c4 local official fmt, strict Clippy all targets/features3m57, doc0 (2m31 compile), release6m53 PASS. Dedicated own temporary compiler cleanup439.7+449.2MiB. New independently restored gzip `762f0d28cc2a0e29d7202bd86e34f9d276b0c9b79e39002346a454d57433925b`, expanded executable `06d6df0f5eefea71043c76c58a741a7484aebd2c6ae6480750c8947c29c84ad2`, cmp and post-clean hashes exact; twelve preceding baseline copies checked before/after, only the restored temporary copies removed. Full integrated ordinary source/native wrapper exit0, exact 100 raw reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-5313b8c4-*`. Correction changed a single documentation generator script, not production, fixed reference fixtures or ordinary executable comparison.

C extension31 source closed62 and manual/stop186 conditions exact, independently measured49 ordinary normal tests and 10 closed/20 manual-stop native snapshots; legacy app scopes unchanged. E shared-child grouped Cargo exact two selected direct parents, common updated child deduplicated, independent Keep preserved, actual fixed offline old/new/repeat/stale and both Git formats local candidate frozen; separate ordinary grouped typed gate, predecessor modes preserved. Perf npm root exact alias local/registry identity 12 fixed profiles/16 owners/11 edits, three proper prefixes/two fresh pending source observations, 104 normal tests and 2974 CLI/1411 old stdout pairs equal; no lock, live registry or broad range/independent aliases inferred. No actual external operation claimed. Main remains unchanged; latest previously successful plain CI334 and existing mandatory held results remain separate.

Four-lane observation: A completed the local wrapper, documentation synchronization correction in ordinary CI queue. E Cargo shared-child caret overlap source short, C combined known69 dashboard/refresh source short, Perf Helm fixed index source-only comparison planned in that order, with source results before native implementation. No stopped work resumed.

### 2027-01-01 19:25:48 UTC: corrected ordinary CI336 success

The one ordinary Python documentation synchronization failure in CI335 is resolved without a changed test or production source. Exact correction local `2be7465e144587e3d6ba2ffa6cf655ab4ab70630a75bf5be713fd24335340874`, remote `edcae36b7065fd8afe2d812cf94cba9313faaecd7d7fd73859cf43b2769d7a9a`, tree `147487639bf730e68631e792f250cc3abe713aa6efdf95522490d4519d15f9d7`, ahead590/behind0. CI336 run53185372544 test164698281853 terminal success: **2045/2045 Rust** (1 slow), 34 documented skips; Python922, ordinary workers11/11. Last timestamped test log `2027-01-01T19:23:53.9240919Z` (approximate latest age1m54s); oldest extant plain CI311 from its last timestamped log 2026-12-31 22:49:36.0942728Z approximate age20h36m12s. Exact completion timestamp unavailable. Main and oldest branch compared again unchanged (main `44d079fadfeec917d9c573703fa219b9258e6ca0f5ce554c79f1db555503381f`, oldest ahead111/behind0). CI335 superseded/red remains distinct; CI336 is latest plain green. Preview archive `db7390bd02af675090e750168a876217ddb5a5aa08a57916a240df8c025c49c1`, executable `a1fdc69765ffd8ce69f4c4d13e286334d539089fb01ac59035bd8133af4ad339`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual interrupted exit72/restored/source unchanged/wrong pin refused/no retry rename. Local exact production-tree parity, full 100 previous wrapper raw reports and correction-only generated ledger 3/3 are recorded immediately above. Existing mandatory held Reference/coverage/isolated uv and acceptance remain separate from normal CI success; no release or main authorization implied.

Four-lane observation: A ordinary corrected CI success; C combined known69 dashboard/refresh fixed source12 body/18 refresh and 50/50 ordinary tests pass, strict style correction and independent native in progress. E fixed offline Cargo overlapping two-owner caret source passed, native preparation complete and waits on C. Perf fixed Helm source12 passed after one metadata assertion correction preserving identical raw observation, native preparation complete waiting for E. Workspace ~182MiB free. No stopped investigation resumed and no external human-only completion claim.

### 2027-01-01 20:37:35 UTC: verified ordinary increments fast-forwarded to main under owner direction

The owner explicitly directed normal verified engineering increments to be reflected on main without waiting for unrelated final completion/release conditions. Existing required gates, isolation and workflow conditions are not relaxed; previous mandatory Reference/coverage/isolated uv results remain recorded and final completion/release is not declared. Two non-force expected-old-SHA fast-forwards were actually accepted and independently re-read. First, `44d079fadfeec917d9c573703fa219b9258e6ca0f5ce554c79f1db555503381f`→`edcae36b7065fd8afe2d812cf94cba9313faaecd7d7fd73859cf43b2769d7a9a` (590 commits, zero behind): corrected CI336 ordinary complete and exact source100 local comparisons. Previous ordinary ancestor branches including CI311 are no longer unreflected. The historical Reference workflow diff was separately checked as two added ordinary comparison commands and no removed line, not a relaxed condition. Second, `edcae36b7065fd8afe2d812cf94cba9313faaecd7d7fd73859cf43b2769d7a9a`→`fab4d584f7a3a7f42a1156f6a6fc6b9c4b1caf586d5b1acd42d8634af71c7e35` (19 commits, zero behind, 137 changed files, zero workflow file changes). Remote comparison after each update returned identical, ahead0/behind0. No force, protection adjustment, retry or unverified deployment. At this observation main is the latter exact hash and the previously unmerged ordinary candidate age is closed, not reset or hidden; prior mandatory failures remain a separate final acceptance/release hold.

Exact latest local `93cf84956bf2dc0134a036c25ec97d551fc14ffd3f4a6bb40acdaa7d3971bc26`, remote main `fab4d584f7a3a7f42a1156f6a6fc6b9c4b1caf586d5b1acd42d8634af71c7e35`, tree `da4f961c5444dea176be88fd6159c1062e8bbe0a5e993c7530071069933e07e0`. Ordinary CI337 run53191391309 test164717368509 terminal success before main promotion, **2049/2049 Rust** (1 slow), 34 documented skips; Python922, ordinary workers11/11. Last timestamped job log 2027-01-01T20:13:43.7586376Z (approximate promotion age24m, exact workflow completion timestamp unavailable). Preview archive `93699f11f9c060f77cdf822328dfda7373a338f5f2239aa98df79fcb73c39712`, executable `fcc1309c857f8a260b7de7237c9da9f0c7e8b22ce6da8ee16081e901f69f4db7`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual interrupted exit72/restored/source unchanged/wrong pin refused/no retry rename. Automatic main-triggered check status is distinct from this pre-promotion evidence.

Exact local official fmt, strict all-target/all-feature Clippy3m41, doc0 (2m23 compile), initial ordinary release jobs2 interrupted by SIGKILL; same unchanged source and release flags, one normal jobs1 retry passed9m01. Initial compiler output, both logs and hashes retained. Own ordinary compiler cleanup440.4+450.8MiB. Immutable gzip `b65c39d3a82b86f9abfddd9a8eb3ded650379a57cf02eaaf68908ab409b1eca3`, expanded executable `f4fc804a491761c24263bf362467ba35807607d44361c20c5eb537c48db6b030`, independent restore/cmp/post-clean SHA exact. Thirteen historical binaries restored and pre/post digests exact, only own temporary copies removed. Full integrated wrapper exit0, 106 raw reports under [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-93cf8495-*`.

Combined69 exact original ordinary dashboard body12/refresh18 fixed source actual and native18 (207 represented/30 synthetic unsupported result records; unchanged6/update12), prior app/dashboard default unchanged and live issue operation false. Initial C ordinary50/50, style-only strict correction and final official stable targeted1/1, independent native18 all success; prior interrupted Ohm recompile recorded separately. Cargo ordinary overlapping two-parent caret dependencies exact source old/new/repeat and stale hold, one shared child advances by common finite lower bound, independent keep unchanged; native both Git formats actual/fixed, 47+12 normal tests and predecessor routes pass, no general solver. Helm supplied actual fixed repository index 12 ordinary cases,9 edits, current2/pending-only1, full fresh ready0 and source pending3; original digest metadata retained only as observation, no digest write or actual chart download/lock. Native109 ordinary and3167 CLI including old1523 pairs exact; first source comparator digest assumption corrected without changing actual observed bytes or inputs. Existing labels/public/lock authority unchanged.

Four-lane observation: A local and normal hosted success promoted, docs evidence now recorded. E next fixed Cargo incompatible-major parallel child rows source-only prepared and given short slot; C exact69 combined source-auto rebase condition helper source-only prepared; Perf fixed Hex public JSON Mix/Rebar ordinary source-only prepared, all in E→C→Perf order. Workspace ~170MiB free and private reversible output area monitored; no stopped work resumed.

### Main-triggered results after the two ordinary fast-forwards (observed 2027-01-01 20:57 UTC)

Ordinary main CI338 and preview110 on edcae36b both terminal success. Automatically triggered Reference121 run53193615918: verify success, compare fails at existing uv ordinary namespace preflight (`namespace_unavailable, status=1`), aggregate line coverage 78976/93866=84.14% against unchanged85%; functions7241/8473=85.46% against85%, regions94495/116131=81.37% against80%. Later main fab4d584 ordinary CI339 and preview111 also terminal success. Automatically triggered Reference122 run53196237898: verify success, same existing compare/uv namespace preflight and aggregate line coverage79235/94270=84.05% against85%; functions7268/8511=85.40% against85%, regions94784/116591=81.30% against80%. These are observed automatic results only, no rerun or stopped investigation. No additional failed job is observed. Latest final acceptance remains not met, and the normal main progression is separate from the final mandatory lines/isolated uv requirements. Do not remove required checks, optimize the denominator, hide the failure or count external-human exclusions as successful checks.

### 2027-01-01 21:39 UTC: recovery of the existing environment and ordinary regression expansion

The existing environment briefly disconnected during the Hex strict Clippy check. Reconnected to the same environment and verified persistent Git/source/raw captures were intact; temporary `/tmp` and `/dev/shm` contents were no longer present, including the previous thirteen separately verified temporary binary archives and prior wrapper scripts. No cleanup or environment replacement was performed. Historical digest/cmp/raw observations remain valid for their actual earlier checks; the temporary executables cannot now be re-expanded. The Hex native ordinary113/113 and 3376 CLI comparisons were already captured durably; initial strict Clippy completion was unobserved, so the exact same source and pinned official stable toolchain were used for one fresh ordinary Clippy check, which passed3m32. Source and fixture unchanged. The new ordinary-only replay script preserves the fixed ordinary profiles and uses a newly built preceding exact main source executable for fresh comparisons, explicitly not a recovered historical binary. Existing required workflow and coverage denominator/floors are unchanged.

To address the ordinary regression coverage gap without broadening the accepted behavior or replacing any existing test, six new direct tests now exercise normal Helm disable/re-enable, companion locks/second charts/missing dates; undated Cargo releases with root/manager/minor release age, normal workspace/edition/second dependency/lock layouts; Python common lock/comment/mixed-range/project metadata/development declarations and a separate npm label-based sibling within the same ordinary plan. The exact local candidate at the first targeted check `bde43fa6f4a9e63a994b269ba8e4495a4aaa6aaf98165ecafcca81248b28d508` ran all three standard test binaries: Cargo4/4, Helm4/4, Python7/7, **15/15** including all prior nine and six new regressions. No production changes for these tests. Full integrated ordinary/compiler/hosted verification follows; aggregate line coverage impact not yet measured. Main remains `fab4d584…` pending verified increments.

### 2027-01-01 22:22:25 UTC: ordinary main third fast-forward and exact recovered baseline comparisons

Exact local `5d5132bed32c9710a82f453a56463c7873924ded79c237de386c284ea3a3bcd4`, remote `582fc968f8da963bdf487a8b0bdde4223ee5de398c47b1166b6cba0bc9b37644`, tree `b8a96f4466b4fc0c36e654184948d75d2da9408487f372cf9647377b431901e8`. Ordinary CI340 run53203815910 test164756791787 success, **2059/2059 Rust** (1 slow), 34 documented skips, Python922; ordinary workers11/11. Last timestamped job log 2027-01-01T21:57:08.7008043Z. Preview archive `8254ef522b66d80f196e825c63265444f3fef12974da3bfc604dc9790c5573ae`, executable `137cbdd719b4a79b84e51856531295933cd2f3ae8a3e74e4e971be2479317bc7`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual interrupted exit72/restored/source unchanged/wrong pin refused/no retry rename. After exact local ordinary confirmation, the owner-authorized non-force fast-forward from `fab4d584f7a3a7f42a1156f6a6fc6b9c4b1caf586d5b1acd42d8634af71c7e35` to `582fc968f8da963bdf487a8b0bdde4223ee5de398c47b1166b6cba0bc9b37644` succeeded (22 commits,144 files,zero workflow changes,zero behind,expected old SHA). Remote re-read identical, ahead0/behind0. Automatic main tests and aggregate coverage not yet observed for this revision; prior final mandatory line/isolated uv remains held. Ordinary CI and owner-approved incremental promotion remain distinct from final completion and release.

Exact ordinary regression15/15 including six new cases recorded above, official fmt/Clippy3m02/doc0/release11m38 all passed. New compressed artifact independently restored/cmp and digest after cleanup: gzip `27e62376c3961d4bd500ee96cba6af781b3a35a9a42f9140141af0771f5c54cd`, executable `3d89eb7b6135dc90364660937936b70258ed410f3ecabaebad1cf9ecc2c3c66a`. The preceding main source `93cf8495…` was independently rebuilt from its exact Git `src` tree `88a7d939114936fd55478d665406167c35cd98eac9ee56b92fe6dad9e46c31b8` and Cargo files (tar SHA `b22b5b2416a1367c2f4c826beb29439f7fc4ec417dc80dfc1baef9bc3cc74495`) with existing stable release tools6m24. This reconstructed binary and gzip **exactly match the earlier lost artifact**, executable `f4fc804a491761c24263bf362467ba35807607d44361c20c5eb537c48db6b030` and gzip `b65c39d3a82b86f9abfddd9a8eb3ded650379a57cf02eaaf68908ab409b1eca3`; both newly measured checks preserved durably in the existing workspace, no storage provisioning. No claim of rebuilding the twelve earlier historical archives. Own current and preceding compiler output cleanup only (release451.5+450.8MiB).

The reconstructed ordinary-only replay returned0, **111** actual raw profiles against the current executable and the newly reconstructed digest-identical preceding main executable. Raw [ordinary-reference-evidence](ordinary-reference-evidence/) prefix `independent-5d5132be-*`; six-new-target regression log is also captured. Independently compared all 106 previous report JSON/JSONL fields with their fresh reports, except the two explicitly named binary identity keys. 65 equal except executable identity; remaining41 differ only in freshly created local Git commit identity fields (`commit`/`local_commit`), all other values including tree, output hashes, states and counters identical. [History comparison](ordinary-reference-evidence/independent-5d5132be-historical-report-comparison.json) SHA `8d520836655e19f107274231e060927d7cc78f219320add3c25645769bf21ef2`. Earlier actual historical binary comparisons are retained, not misrepresented as newly executed at those old binaries. New comparisons use the exact preceding main and fixed source. Existing required CI/reference gates untouched.

C all-known69 source-auto ordinary rebase: fixed source345 conditions, native36 snapshots/414 rows (198 unchanged,144 rebase intent,72 pending hold), normal51/51 and strict, production unchanged. E finite ordinary Cargo incompatible-major parallel child source old5/new6 lock nodes, child1 retained and child2 added, qualified edges exact; both Git formats actual/fixed candidate and previous four modes plus prior lock-only pass, 48+12 normal, no general resolution. Perf exact supplied public Hex Mix/Rebar20 source profiles,16 edits, four fresh pending observations,40 in-memory lookups, normal113/113,3376 CLI and1598 prior pairs; comparator array parser corrected and actual recovered final strict Clippy passed, old binary cmp had been verified before temporary volume loss, now distinct integrated reconstructed check. Generic transport/lock/runtime not inferred. Six new ordinary regression cases contributed to the normal Rust test count (not yet a measured aggregate coverage claim).

Four-lane current observation: A local+ordinary hosted fully verified and promoted; C fixed display/checkbox carry and legacy renderer positive source short directed, then native gate, followed by E ordinary existing Cargo/NuGet real source-based CLI integration regression and Perf ordinary npm/HTML/Hex plus PVP/metadata display test additions. No stopped security task or external human-only action resumed. Workspace 151960KiB available after newly durable ~16MiB compressed archives and raw reports; capacity monitored.

### Third main update automatic checks (observed 2027-01-01 22:38 UTC)

Main `582fc968…` automatic CI341 and preview112 terminal success. Reference123 run53208663046: verify success, compare existing uv ordinary preflight `namespace_unavailable, status=1`, unchanged aggregate line79506/94645=84.00% against85% (roughly 943 additional covered existing source lines if denominator stayed fixed), functions7292/8539=85.40% against85%, regions95088/116997=81.27% against80%. No new failed job; aggregate remains final hold. Compared with prior main, both source denominator and covered lines grew, so raw new tests do not alone imply improved percentage. Current focus is meaningful ordinary positive and documented layout/control regression testing of already implemented source-backed behavior rather than increasing production denominator or altering coverage. C two ordinary display regressions complete, E fixed Cargo/NuGet executable lifecycle positive regressions, Perf ordinary existing selector/PVP/metadata/display regression tests and A fixed Go one/two-level MVS executable lifecycle tests prepared; full actual state is tracked separately. No threshold, exclusions, instrumentation or required workflow policy change. No canceled investigation resumed.

### Ordinary test-only regression integration (observed 2027-01-01 23:09 UTC)

Exact candidate local `ded28606335a2e8aa3d10a3cff1351098497e727d7d330cdf7d94d637eb79f18`, remote `2853bca65e697ac71bd06edb0729a1b932e777930cf06ddee3f23f308a103e0b`, tree `f314d08408b0a8af5ac4d17875c90ecc7acaf6aa00c28e83794e3e946f264e92`, main comparison ahead19/behind0,140 files, **no production src/Cargo or workflow changes**. Exact stable normal nine targets103/103 zero skip: 2 Go MVS (both formats),5 Hex,5 HTML,24 npm,9 Cargo/NuGet (40 positive local fixture transactions),53 original tree,1 metadata,2 replacement,2 PVP. Strict all-target/all-feature Clippy3m20, fmt, doc0 pass, normal own compiler clean693.5MiB. Four new fixed source/native display reports and fixed deterministic NuGet fixture regeneration1/1 additionally passed. Evidence prefix `independent-ded28606-*` under [ordinary-reference-evidence](ordinary-reference-evidence/); raw test log preserved gzip SHA `51293b29b645f4b2f1cab8e0fa2107cbdd57ce96adf7bed8539f05825ca5cb63` verified decompressed bytes equal. No claims about line coverage until actual hosted aggregate.

The exact preceding production source tree `6fcc73b2cf080918a47265c1f46da35e0277c6fabf0edd2e7deb628d1b3b2df1` and Cargo.toml/Cargo.lock, all previous ordinary fixed fixtures and comparator bodies are unchanged. Only two new display fixtures and new comparators/test fixtures were added; existing scripts changed only to register new comparisons. Therefore the independently verified existing release executable `3d89eb7b6135dc90364660937936b70258ed410f3ecabaebad1cf9ecc2c3c66a` and preceding 111 normal integrated comparison evidence remain exact production-input evidence for this test-only delta. Rechecked the immutable executable and gzip expanded digest, executed the four added ordinary display comparisons one-by-one against that same binary and regenerated the new ordinary NuGet test bundle. No claim of a new release build or rerunning the prior 111 in this test-only revision. Hosted normal CI342 uses existing unchanged standard full tests and build; it is separately pending, and main update waits for its terminal ordinary success. This is reuse of byte-identical input evidence, not a changed required gate or threshold.

Next ordinary source-backed work: C exact33 current/previous same-group transition fixed source66/66 success, native gate under way; E separate existing synthetic pnpm normal optional/required cohort and untouched importer regression source-only; Perf original joint fixed10 ordinary read-only positive regression prepared. No production/authority expansion, no stopped investigation. Workspace capacity still monitored, durable previous archive and current executable checks intact.

### 2027-01-01 23:14:38 UTC: ordinary test-only main fourth fast-forward

CI342 run53212804019 test164785360601 terminal success at exact remote `2853bca65e697ac71bd06edb0729a1b932e777930cf06ddee3f23f308a103e0b`: **2088/2088 Rust** (1 slow, +29 from prior), 34 documented skips, Python923 (+1 fixed deterministic fixture regeneration), ordinary workers11/11. Last timestamped log 2027-01-01T23:12:32.4408723Z. Hosted preview archive `8254ef522b66d80f196e825c63265444f3fef12974da3bfc604dc9790c5573ae`, binary `137cbdd719b4a79b84e51856531295933cd2f3ae8a3e74e4e971be2479317bc7`, SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40` all match preceding production revision exactly; actual recovery interrupted72/restored/source unchanged/wrong pin refused/no retry rename. Local nine target103/103 ordinary, strict Clippy/fmt/doc and four new source/native + fixed independent fixture regeneration unchanged source binary evidence recorded above. Owner-authorized expected-old-SHA, non-force main fast-forward from `582fc968f8da963bdf487a8b0bdde4223ee5de398c47b1166b6cba0bc9b37644`→`2853bca65e697ac71bd06edb0729a1b932e777930cf06ddee3f23f308a103e0b` accepted (ahead19/behind0,140 files,production and workflow differences empty), remote re-read identical ahead0/behind0. This moves meaningful ordinary regression additions immediately without changing source or mandatory criteria. Main automatic aggregate line coverage for this exact test-only revision is pending; no measured aggregate uplift claimed yet. Existing final uv/coverage hold and external human-only exclusions remain separate. C ordinary exact33 transition actual source already passed and native underway, then E normal pnpm existing synthetic owner cohort, Perf original joint fixed positive tests. No stopped work resumed.

### Fourth main automatic mandatory observation (2027-01-01 23:30 UTC)

Reference124 run53214749981 on exact current test-only main `2853bca…`: verify success and preview113 success; comparison still fails at uv ordinary `namespace_unavailable, status=1`. Coverage job164791516783 did not reach the aggregate table: existing OCI interruption/recovery test `interrupted_dispatch_keeps_recovery_reads_but_no_writer` (`tests/oci.rs:467`) reported `Err(Unavailable)` and the normal coverage test command exited101. This is an observed existing automatic job result, not a reproduced or investigated cause; no security/dispatch experiment, rerun, settings change or exclusion. The 29 additional ordinary tests are certified by ordinary CI342, but the aggregate percentage after the test-only change is unknown, not 85% or guessed. Prior latest actual line84.00% remains a final unmet checkpoint. Automatic main CI343 was still in progress at this observation. Any further normal verified increment is distinct from this unresolved mandatory result and final release acceptance; existing requirements retained.

### Ordinary test-only transition/cohort/joint integration (observed 2027-01-01 23:43 UTC)

Exact local `701b64646c94eff74b2f551629717be70f5088358e6622c297ddf7206663c162`, remote `5932f9999c92b457173f37fe99e4727f7c3ae8c08f3586f3bac23b34984021ea`, tree `050665f264b3a9736e4bfcef01c30fa7b756e69f15f77bcfdced2a144b67886d`, current main ahead13/behind0,20 files, production/Cargo and workflow files unchanged. Exact local targeted new current/previous Group membership1/1 (53 other tests explicitly filtered here; independent full54/54 already passed), normal pnpm workspace branch6/6 and original joint2/2, all9/9, strict all-target Clippy3m01, fmt/doc0, own compiler output cleanup661.8MiB. The new fixed transition source/native comparator returned0; original supplied public source fixture was independently regenerated byte-identical SHA `820b47f286f98765eb9532a2c1238ea04536394d46325fef0cd0d928f54024e8`. Prior exact production input identity and durable main binary `3d89eb7b…` unchanged; previous release and existing comparison bodies/fixtures remain valid, no claim of newly rebuilding or rerunning all old comparisons. Raw source and reversibly compressed normal logs prefix `independent-701b6464-*` under [ordinary-reference-evidence](ordinary-reference-evidence/). Ordinary full hosted CI candidate started, main promotion waits on it; current previous main automatic CI343 terminal success. Reference124 existing OCI Unavailable before aggregate and uv hold remain explicitly unresolved, not a measured coverage pass or retried diagnosis.

Independent C source66, native12/198 rows: forward10 update/11 unchanged/12 pending hold, reverse13 update/20 unchanged, natural converged same source/manual edit/incomplete readback outcomes verified, all read-only ordinary intent, no operation or production change. E normal existing synthetic pnpm ordinary root+member mixed required/optional and all-optional cohorts merging into an already-retained target, four positive transactions across both formats exact three paths, untouched importer and dirty index preserved, independently normal53/53. Distinct from actual SDK source claims. Perf original joint existing actual public supplied-file witness all ten profiles,120 observations,221 flat/103 branches/195 members/26 drops, exact order and URL/timestamps, two normal direct CLI tests, existing source captured earlier and no new tool runtime. Next C common-to-expanded source-only fixture, E ordinary synthetic npm two-owner normal regression, Perf fixed ordinary composite test-only profiles ready; next worker slot sequential. Production denominator/gate/threshold unchanged.

### 2027-01-01 23:59:41 UTC: fifth ordinary test-only main fast-forward

CI344 run53217610433 test164800541307 terminal success: **2092/2092 Rust** (3 slow, +4), 34 documented skips, Python923, ordinary workers11/11. Last log 2027-01-01T23:57:15.4920406Z. Hosted archive `8254ef522b66d80f196e825c63265444f3fef12974da3bfc604dc9790c5573ae`, executable `137cbdd719b4a79b84e51856531295933cd2f3ae8a3e74e4e971be2479317bc7`, SBOM unchanged `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`; actual interrupted72/restored/source unchanged/wrong-pin refused/no retry rename. These hosted artifact digests again match the unchanged production revision. Following targeted local9/9 and independent fixed comparison evidence immediately above, owner-authorized expected-old-SHA non-force main FF from `2853bca65e697ac71bd06edb0729a1b932e777930cf06ddee3f23f308a103e0b`→`5932f9999c92b457173f37fe99e4727f7c3ae8c08f3586f3bac23b34984021ea` succeeded (13 commits/20 files; production and workflow differences empty, zero behind), owner direction to continue ordinary verified increments. Remote re-read identical ahead0/behind0. Current automatic mandatory results pending; previous Reference124 `Err(Unavailable)` before aggregate and uv preflight remain separately held, previous measured line84.00 unchanged until actual new number, no stopping or altering verification. No claim that unrelated mandatory check has passed.

Next four-lane observation: A candidate promoted; C exact common→expanded ordinary source69+capacity4/72, native55 and8 snapshots/132 all passed (test-only); E exact ordinary synthetic npm shared transitive dual caret4 local transaction, normal27/27 strict pass (test-only); Perf fixed ordinary composite read-only selection/group age regression underway. Continue meaningful ordinary tests without production denominator inflation; no stopped investigation or external operation. Workspace available approximately140MiB after durable artifacts and evidence; no unrelated cleanup.

### 2027-01-02 00:17 UTC: actual aggregate coverage requirement verified on test-only main; isolated uv still held

Main `5932f9999c92b457173f37fe99e4727f7c3ae8c08f3586f3bac23b34984021ea` Reference125 run53219787953: coverage job164807441473 terminal success with unchanged aggregate requirements and unchanged production denominator: lines **85383/94645 = 90.21%** (minimum85%), functions **7828/8539 = 91.67%** (minimum85%), regions **101447/116997 = 86.71%** (minimum80%). Actual line gain +5877 covered and +6.21 percentage points from previous measured 84.00%; both exact source and denominator unchanged, no excluded lines or adjusted minimum. Reference verify success, preview114 success; compare job164807441429 still fails at existing ordinary isolated uv preflight `namespace_unavailable, status=1`. Reference125 overall failure solely on that existing compare job. No rerun, security/dispatch investigation, isolation or workflow change; earlier Reference124 aggregate absence is still historically recorded, now superseded as a current aggregate checkpoint by actual Reference125 success. This closes the measured aggregate coverage requirement at this exact main revision, not global full acceptance or release. Other AC evidence remains required, and the current uv hold is not treated as an excluded external-human action.

Next exact test-only local `d67cc219dab3066e3e636996a9fd39776066697445579b20822baefd98458df2`, remote `2479501906d8792b0f38ef6a925447a22c6dacc80ed4d0cb68ff7bcfdef93a3a`, tree `f4712fd13ab875051b44d07d02236d1372cdb03adf1eb4a647a05267a4c55bba`, ahead10/behind0,15 files, production and workflow differences empty. Exact targeted normal12/12 (common expansion1/1 with54 others filtered here and independent full55 already green, npm lock-only branch3/3, composite8/8), fmt/strict all-target Clippy3m04/doc0, own compiler output clean661.8MiB. New fixed common transition quota actual source/native separately re-executed against exact unchanged durable production executable `3d89eb7b…`, raw SHA `b247e5e4f51560d5b27f2dc3e7b277d24037646039d3aa611198f7d61fd86463`, new logs prefix `independent-d67cc219-*`. Existing release and earlier 111 ordinary reports remain matched to the exact same production/old comparator inputs in this test-only delta; no claim of a new release rebuild. Full hosted CI candidate pending before main advance. Independent C source69+4 capacity/72, native8/132, full55; E normal synthetic npm dual-caret LF/CRLF both formats four local pair transactions, normal27; Perf ordinary composite two profiles/4 scopes/5 age conditions40 CLI, 380 locked/220 candidates,78 selections/56 groups, eight positive direct tests. No production changes. Current next C UTC-hour+branch count source/native, E Bun/Yarn normal single owner tests, Perf two previously prepared source-based ordinary regression files. After these verified regressions, return emphasis to independently measured ordinary feature gaps while preserving coverage, not generating redundant tests to raise a metric. No stopped work resumed.

### 2027-01-02 00:41 UTC: next candidate ordinary hosted run cancelled, advance withheld

Candidate `2479501906d8792b0f38ef6a925447a22c6dacc80ed4d0cb68ff7bcfdef93a3a` CI346 run53221496814 job164812997250 completed **cancelled**, not a full CI pass. Hosted fmt, retry replay, dependency review, strict Clippy, all-feature Nextest, doc/debug/path-remapped preview, Python tests, and preceding automated stages reported success; the offline npm/Cargo/Bundler worker step was cancelled. No conclusion of worker success or failure is inferred from cancellation, no rerun or bypass performed. Main remains at `5932f9999c92b457173f37fe99e4727f7c3ae8c08f3586f3bac23b34984021ea`; its own CI345 and preview114 finished successfully, and Reference125 coverage passed 90.21% lines. Existing Reference125 isolated uv compare hold remains unchanged. Retain the entire unadvanced candidate in history and combine only independently verified new ordinary regressions for the next exact candidate, obtaining its full normal hosted confirmation before advancing main.

### 2027-01-02 00:58 UTC: ordinary UTC/leaf/pin integration candidate

CI346's exact hosted aggregate before cancellation was 2102/2102 Nextest passed (7 slow;34 preexisting skipped) and Python923; the workflow has an unchanged 20-minute timeout. Candidate worker conclusion is unknown, not passed. The current environment has no Podman executable; running that exact unfinished CI worker step locally would require the pinned three OCI images and an approved OCI runtime. No installation, image pull, environment change or retry was attempted. Worker source/configuration/tests and production/Cargo/workflow inputs remain byte-identical to the worker path previously completed at main CI345; this is evidence of unchanged inputs, not new execution. Final mandatory conditions remain held.

New integrated local `a1297e4e9b6bdcfb61934883969bb7260dd203470b529d76ae3e9448ad4a4df8`, remote `e91ec537c7472f089b63b2ca399fdff48bdd4b5f626d4a9b7e18e8e6bd3f60b9`, tree `de1bd8e4d222a42534b485ae0fdb97283da61c7bd5d60ec645caaed935e3c46b`, ahead20/behind0 to main, 29 files, production/Cargo/workflow diff zero. Exact local official test-only target 20/20 (new original UTC composition1/1, remaining55 filtered here and independent full56/56 already verified, Bun6/6, Yarn8/8, original literal replacement3/3 and raw pin2/2), fmt, strict all-target/all-feature Clippy3m01, doc0, own 692.6MiB generated output reclaimed. Independently fixed source UTC10 plus branch-capacity6/112, native30 snapshots/510 decisions exact: 121 create,95 pending checks,254 quota holds,30 unchanged,10 update,128 branch limit and10 existing-branch create; legacy count equality. Raw SHA `92c73c4478f63e1dd4fb365d8162901a8fc084d54fb66f9e8ffe28beaafd5298`, logs prefix `independent-a1297e4e-*`. C standalone56 and independent comparator, E ordinary synthetic single-leaf Bun/Yarn4 transactions in both Git formats, ordinary14, Perf ordinary native preview42 CLI and5 tests all verified. Production source remains `6fcc73b2…`; durable verified executable `3d89eb7b…` restored from archive and hash rechecked before/after the new comparison. Previously measured 111 unchanged comparator inputs are not again claimed as new executions. Next branch `agent/a-independent-ordinary-utc-leaf-pin` created for normal hosted verification. No workflow or permission changes. Next independently source-backed ordinary feature lanes: C same-candidate maintenance held facts, E Go grouped MVS, Perf Galaxy v1 finite role. All source-only followed by actual before native.

### 2027-01-02 01:15 UTC: sixth verified ordinary main advance

Hosted normal CI347 [run53226258033](https://github.com/mkusaka/renovo/actions/runs/53226258033), job164828497476, terminated **success** on candidate `e91ec537c7472f089b63b2ca399fdff48bdd4b5f626d4a9b7e18e8e6bd3f60b9`. Nextest 2110/2110 passed (1 slow;34 existing skipped), Python923, offline worker test11/11 (9 filtered in that specific worker invocation); fmt, strict Clippy and remaining CI steps all successful. New ordinary 20 local regressions and exact independent source/native comparison already passed, same production inputs. The previous CI346 cancellation remains historical, not relabeled a pass; the successor's complete hosted run provides new actual confirmation. Read-only compare against then-current main `5932f9999c92b457173f37fe99e4727f7c3ae8c08f3586f3bac23b34984021ea` verified merge base exact, ahead20/behind0,29 files, no production/Cargo/workflow change. Applied normal `force=false` ref update with expected old SHA, successful; separate read-back compare returned main/base/merge exact new SHA, ahead0/behind0/status identical. No protection, workflow, permission or mandatory acceptance threshold changed. Track its newly triggered automatic main checks separately. Last actual coverage remained 90.21% lines on previous main, not inferred as a fresh measurement. Existing isolated uv final hold remains.

Actual next ordinary source observations (not yet integrated native verification): C same-candidate preservation of maintenance source facts6 groups/9 members without admitting workers; E grouped Go MVS Alpha/Top shared indirect lower requirements, selected Middle1.2, old8+new6 exact checksum rows; Perf 12 Galaxy V1 fixed role profiles/24 lookups,6 edits, case-specific separate DataDog/datadog and actual created-only age; A Maven literal 12/24 lookups,89 inert reads,7 exact edits and fresh no ready,3 pending. The first three native independent gates are serialized C→E→Perf, then A exact integration and native Maven. No real registry, tool/worker execution outside fixed ordinary metadata SDK captures, no actual external operation or stopped investigation. New Maven adapter draft is not yet tested and is not part of main advance.

### 2027-01-02 02:20 UTC: main coverage sustained and integrated ordinary feature candidate passes local full replay

Main `e91ec537c7472f089b63b2ca399fdff48bdd4b5f626d4a9b7e18e8e6bd3f60b9` automatic CI348 and preview115 complete success, Reference126 run53228035736 coverage job164834237938 complete success actual **lines86188/94645=91.06%, functions7889/8539=92.39%, regions102261/116997=87.40%** versus unchanged85/85/80 floors and identical denominators. Verify and existing automated fuzz jobs reported success. Existing compare job164834238124 is still failure only at `uv schema ordinary preflight: namespace_unavailable, status=1`. This gate is not rerun or waived. Reference125 historical coverage90.21 on preceding main is superseded as current actual checkpoint.

New exact ordinary candidate local `488c24b6021a94a8a0b1eae844e8493c2bd0ad0df9593aa295e85977792be7b8`, source tree `25515d375d59ba60b0365e5c78082e2848981ec69aac7fb5d2294f4e17f94dfb`. C same-candidate maintenance fact projection retains 6 held source branches/9 members,69 known/10 unknown, source2/6 and native6, ordinary57/57; E grouped Go actual two selected direct roots, maximum common indirect selected Middle1.2, old8+new6 checksum rows and 8 reviewed module tuples, both Git formats actual/fixed and prior one/multilevel regressions, ordinary12+32; Perf Galaxy V1 exact case-specific role metadata source12/24,6 edits, ordinary134/134 and old31/inventory8 plus242 adjacent pairs; A Maven single supplied ordinary direct coordinate/source12,89 inert reads,7 edits, source fresh ready0 and3 pending, native31 command and31 legacy-label pairs identical, no live registry or solver. New production fields only on ordinary offline plan/patch, unsupported mixed Maven/Galaxy input held, old commands unchanged. All independent strict checks pass; earlier source-only drafts were not treated as tested until actual gates.

Integrated official stable local targeted18/18 (Maven1 covering all12, Galaxy4, maintenance1 with56 other filtered in this invocation, Go12 with660 others filtered), fmt, strict all-target/all-feature Clippy3m24, doc0. Following registration and generated capability ledger3/3 test, exact official `release` build10m40. Immutable durable compressed executable `renovo-a-ordinary-maven-galaxy-go-immutable.CbyUTm/renovo.gz`, 8,142,077 bytes, SHA256 `18a5bd86b79f6243c10f6f5f36bde0464754ceef5ff5ea50962ecdabaaf2954f`, expanded `a9db44525fb5370c6b4e2520351f300f6c14b4cfbbf03239c135321ed408d7e0`; independent decompress/cmp before and after own release compiler clean383.6MiB/full comparison, previous current-main exact gzip and expanded SHA3d89eb7b… re-verified. **All 126 ordinary wrapper stages passed**, including every prior ordinary stage, new C source fixture exact + native6, UTC30, grouped Go both formats, Galaxy and Maven new source bytes and native with prior-label same-input comparison. Raw Maven `ce3d13a562a5d7783edfbf120716c3a1cad7e7372194d208634408c04a3633e4`, Galaxy `cecf95cc7b382cf9941854c7fa34bce5309aefd474115bb97bcda19ff10ac326`, maintenance `5f2ed272d2118ecaddd335592b978395136f4e5fd60c238d18f4bce19f944947`. Compact exact verified full/local raw log bundle `docs/ordinary-reference-evidence/independent-488c24b6-full-ordinary-logs.tar.gz` SHA `770484035e4a95efbae89ee1074ebfeed80efb5974c4f8604559a1a238def935` with all135 members individually hash/cmp-checked against original durable logs; companion JSON manifest binds exact source/binary and each member. Workspace approximately124MiB free; no unrelated cleanup. Full hosted normal candidate confirmation next before main. Required final uv hold remains, no stopped investigation or scope relaxation.

Next fixed ordinary source rounds C held-literal four unsupported records facts only (no actual worker/admission), E Go finite fanout, Perf nonterminal Galaxy V3 observed page only (not complete catalog admission), then A actual integration. C direct source slot released after wrapper.

### 2027-01-02 02:40 UTC: seventh verified ordinary main advance

Hosted normal CI349 [run53235357175](https://github.com/mkusaka/renovo/actions/runs/53235357175), job164857936399, completed success at exact remote tree `8a862c0629ac1c18785dcf27c4cd3994ed54eaf5fcc7ace83b1214714b30e332` candidate `d0dfb83d3fa6060ed7756ecd08cbce20d91fab8c7775c270dbdfc564afe82cf2`: Nextest2118/2118 (1 slow;34 existing skipped), Python923, offline worker11/11 (9 filtered in that selected worker test), all other normal checks success. Local exact ordinary combined18/18, strict Clippy/doc, release and all126 ordinary comparisons previously passed. Checked compare against then-current main `e91ec537c7472f089b63b2ca399fdff48bdd4b5f626d4a9b7e18e8e6bd3f60b9`: base and merge base exact, ahead24/behind0,53 files, production exactly the known 18 files for the four independently verified ordinary scopes (held maintenance facts, grouped Go, Galaxy and Maven). No Cargo or workflow change. Normal expected-old-SHA force=false ref update succeeded; independent readback compare new main/base/merge identical, ahead0/behind0. Its automatic main gates are separate; final isolated uv hold remains open. Last actual coverage91.06% lines at preceding main, not inferred as a fresh measurement of this larger production tree.

Next local source-only Packagist P2 comparison is prepared from two fixed minified archived pages (19 stable/3 dev, explicit time) with exact root Composer require/require-dev values2.5.1–2.5.4, no PHP platform/lock/Composer runtime or real registry. Actual not yet executed. C four additional already unsupported source-literal facts independently measured source4/native6, ordinary58, strict; no worker/admission change. E Go fanout fixed SDK actual old/new2+fresh1, distinct fixed indirect requirements and old8+new6 checksums; native candidate underway. Perf nonterminal Galaxy V3 source harness initial no-result due exact trailing-slash fixture guard mismatch, fixed one-character ordinary harness correction authorized for one same-input source re-observation after E; first result preserved. Complete V3 catalog not asserted. No stopped investigation resumed.

### 2027-01-02 03:36 UTC: exact ordinary Packagist / held-literal / Go fanout integration all local stages pass

Current main `d0dfb83d3fa6060ed7756ecd08cbce20d91fab8c7775c270dbdfc564afe82cf2` automatic Reference127 run53237263904: verify and existing automatic fuzz jobs success, compare job164864073740 remains existing isolated uv `namespace_unavailable`, coverage job164864073493 failed with an existing sandbox ledger test's `Unavailable` result (instrumented lib returned101). No aggregate coverage for this revision was produced, not a measured below-floor value. Preceding main e91 actual91.06% remains historical, not carried forward as a measurement for new production. No stopped test diagnosis, reproduction, rerun or verification relaxation. Preview116 success; automatic CI350 in progress after long hosted queue; branch CI349 on this exact main previously complete success.

Next integrated exact local `31d0013f0236da920a02323e75c894cabaf75f1f92121babf9dc468f72190f8b`, source tree `a745e78a7a6cc27f729cc25e94ded55e4714903b5d598bf4b8c643b20f641942`. C held-literal same-candidate four exact unsupported source records, subtractive old-wire comparison, three source replacement successes retaining tool-command hold and one source Docker literal Error/zero changed files, all known69/held10 unchanged; actual source4/native6,58 ordinary independently. E ordinary Go finite fanout source fixed SDK old/new2+fresh1, shared/independent two terminal indirect leaves and exact old8+new6 checksum history, actual native transactions/fixed SDK-free both Git formats, 14+32 native, prior one/multi/grouped12 replay. Perf V3 observed nonterminal collection page+3 details source-only6/4 edits/60 in-memory responses, first slash guard failure preserved and one exact corrected replay passed, catalog_complete=false (no native admission). A Packagist actual source12/24/72, explicit historical minified stable+dev pages,8 exact root require/require-dev literal edits and fresh ready0/pending4; first checker future devel timestamp assumption corrected according to fixed source validity window, all source rows before/after identical. Native ordinary32 commands,32 prior-label pairs,4 inventory pairs unchanged, no PHP/Composer/worker/transport/lock. Integrated ordinary direct16/16 (Packagist1 covering12, held-literal1 with57 others filtered in this invocation, Go14 with660 others filtered), strict Clippy3m12, fmt/doc0, own720.4MiB generated cleaned; capability ledger3/3. Exact official release11m36. Durable compressed executable `renovo-a-ordinary-packagist-fanout-held-immutable.WFPtTP/renovo.gz` 8,136,547 bytes SHA `f3c3311b4df00726d43ac4701a5a796884e2723355984842ba53c2da483a12a2`, expanded `456be312614fc020999454ba88802e34761427363f415cfb71b1045d954e0698`, independent restoration/cmp before and after own release compiler clean383.7MiB/full comparison; preceding main exact durable a9db4452… restored and rechecked. **All133 ordinary stages passed** (all prior126 unchanged plus held-literal-source/native, V3 source-only, P2 source/native, Go fanout both formats). Native Packagist raw SHA `aa395e3d2bb604c761e662bc1e13f19f554225ea7b71322d6870eb93a9d8be3b`, held-literal `8ee16d2b9bc2a824d3e3c7648f58e1ae38a489d8f4142e8b1da84c17b745f888`, V3 source `0b3fe550bc46e52377898454f4fa63d648290ef549db081595f17378d81bf78b`. Full/local135+7=142 log members preserved in exact gzip tar `docs/ordinary-reference-evidence/independent-31d0013f-full-ordinary-logs.tar.gz` SHA `41c00cb6ce7b07700259db9816203343a29e29794d6fadf9d274e9fe65300020` and companion per-member SHA/size JSON; every member byte-verified. Workspace approximately109MiB free after durable archive/raw storage; no unrelated cleanup. Normal candidate CI next. No existing gate, environment, protection, denominator or authorization change.

Next fixed source-only rounds: C exact 69 ordinary presentation commit/body/update table/pending/dedup (all79 raw source identities,10 workers held), E successive Go fanout update preserving existing checksum history, Perf RubyGems ordinary metadata-only Gemfile/gemspec without stopped Bundler runtime, A exact Poetry single/pair using prior verified PyPI archive. C direct after this successful full replay. All actual source first, native only on independently observed ordinary evidence.

## Recovered ordinary integration, 2027-01-02

The prior execution workspace became unavailable on reconnect at 04:21 UTC.
Remote main and its historical 133-stage evidence/142 logs were preserved.
In a separate directory on the same existing environment, all fixed public
source inputs and exact approved tools were restored; old and new evidence
are explicitly separated in [the recovery ledger](ordinary-recovery-20270102.md).
Separate normal non-forced main fast-forwards integrated the independently
reverified Go successive/selective fanout, supplied RubyGems exact literals,
Puppet Forge offset-aware dates and ordinary 69-branch presentation. The
new static full PR body remains held. Go/Ruby/Puppet delayed branch CI
subsequently succeeded; C branch CI was cancelled, not passed.

The latest integrated Poetry candidate re-observed source10/15 pins/30
lookups/8 changed files/11 literal edits, native34 compact and34 full
plus60 previous-label and6 inventory commands, 4 source pending.
The restored combined target passed31 fresh tests, strict all-target Clippy,
fmt/doc, immutable release and all **145** whole ordinary comparison stages.
A mechanical source byte-verifier bug found at the 47th stage of the first
whole attempt was corrected with exact d307 source bytes and unchanged
production, then every stage reran from the beginning to terminal PASS.
205 individually verified raw log members including both attempts are
retained at [recovery archive](ordinary-reference-evidence/recovered-62a67d93-full-ordinary-logs.tar.gz)
and [manifest](ordinary-reference-evidence/recovered-62a67d93-full-ordinary-logs.json).
Whole final acceptance remains separate: existing UV hosted namespace
unavailable, unobserved worker/transport/authority, and other mandatory
outstanding requirements are not passed or retried.

## Next ordinary slices, 2027-01-02 UTC

[Seven-condition status and AC mapping](final-seven-conditions.md) records
the agreed final criteria and explicit remaining prerequisites. No final
acceptance is asserted. After the recovered145-stage pass, main sequentially
integrated Go direct-only fanout (unchanged two leaf version selections,
old8→10 checksums, 5 receipts), supplied Jenkins plugin metadata (8 fixed
cases/5 edits/16 lookups), and five pure PR presentation sections for the
same known69/155 roster (held10/13). These were independently actual verified,
with 17+32 Go tests, Jenkins32, C60, and exact prior regressions. Ordinary
normal FF candidates `1ca8a7c4`, `f2178e87`, `bbfec688`; Jenkins CI369
terminal success, Go368 and C371 cancelled at existing unrelated worker
steps and not passed; exact changed-scope local gates independently met.
No workflow/Cargo/approval/authority changes.

Next PEP 723 fixed opt-in exact inline metadata actual10/15/30/8 edits
(source only inert comments) and corrected integrated ordinary30 plus
strict fmt/lint/doc and release10m10 pass. Independent new 34 compact/34 full,
60 earlier label/6 inventory commands matched; 4 source pending.
Full 153-stage next ordinary replay is currently running, not a terminal
pass in this checkpoint. The initial wrong fixture-path regression failure
is retained separately, no expected output or production change in correction.

The next corrected exact combined ordinary candidate
`883c5c63500dbfbf257ab44277eeab34c9ce887cc0d2901ea7d04868e2af8d0f`,
production tree `857239f4a2e94a0a1da7e4207be09b34867778f4268fa8222a59adb53b342b91`,
subsequently passed the complete **153** ordinary source/native comparison
stages in one uninterrupted run, terminal exit0. Release
6ede7ec850ace48e4fac1cd25b7b1e388bc1db0aa608b9f93d2c76e37d2c39bb,
gzip f8a19f4d9de113c4ff0cc82379a468ede85c18809b87b9f224db18490a758620,
and previous binary eb6b52ee… retained unchanged through the replay.
[Archive](ordinary-reference-evidence/next-883c5c63-full-ordinary-logs.tar.gz)
84,893 bytes, SHA256
`7d1615c913e24b793973d3da24a1ccb734908beead4d13eac657482ccf09e2d0`,
[manifest](ordinary-reference-evidence/next-883c5c63-full-ordinary-logs.json)
covers164 individually verified raw log members including the initial
fixture-path test failure and corrected targeted30, actual release and all
153 whole ordinary stages. This is integrated ordinary evidence,
not final P0–P17 acceptance. No stopped investigation was retried.


## 2027-01-02 four-lane ordinary checkpoint

Remote main normal nonforced updates 18–23:
`3efd2c74` PEP 723, `9b21c8cf` exact whole153 evidence,
`6a32f78e` three-owner Go fanout, `2770cfb5` global.json SDK,
`1f2b0cd3` combination regex, `ddee7728` setup.cfg. Each remote
main comparison 0/0 at update. CI375 cancelled at an existing unchanged
held step; 376/378/381/383/386 long queued when updated. These hosted
checks are not reported passed. Existing exact changed-scope local
verification independently passed; no new actual failure or omitted
changed ordinary scope. No workflow, tool permission or acceptance
threshold was changed.

- E Go three-owner/three-terminal source actual 12→20 checksum rows,
  10 exact receipts; 18+32 Rust tests, strict/debug, four actual/fixed
  both object formats and 28 predecessor comparisons all PASS.
- Perf .NET SDK fixed archived index and four channels: eight cases,
  six edits, 16 mocked lookup, 80 in-memory reads, 19 SDK labels/11 stable;
  32/32 ordinary, strict/debug, 22 native commands, 23 earlier label
  and four inventory pairs, 46 neighboring Jenkins pairs PASS.
- C combination regex bounded ordinary unique separate matches:
  seven source cases, six ordinary actual, five edits and one explicitly
  unimplemented last-wins ambiguity; 19/19 ordinary, strict/debug and
  independent seven CLI cases PASS.
- A root setup.cfg exact install_requires: ten source cases, fifteen
  owners, 30 mocked lookups, eight changed files/11 ordered edits;
  34 compact +34 full native, 60 legacy label and six inventory commands
  PASS. No project code, SDK/install/restore, live registry or new
  execution/authority claims for any slice.

Exact assembled checkout `63ec00060809f0e5e814b1bc0c00698b35108df0f7028a80b37fd81553795770`,
production tree `181f1214d76f97eb7a07476696817cae629314931170e36aec1c05cadbb514b8`.
Fresh integrated 61 ordinary +18 Go MVS tests, fmt, strict all-target
all-feature Clippy2m29, docs, capability check and release9m38 PASS.
The initial invalid capability checker option is retained; corrected
existing no-argument command passed, no production/expectation change.
Release binary SHA c0b98e8bc86c74f138bf9c35877060f65e7c4fea65b693efe75ee6df217a6aa9,
gzip SHA17e2df3a57530256be670d0f88c2d52447bc4bc2095aa2537a823a81e0e54ee4,
restoration cmp exact. Complete **161/161** terminal fixed ordinary
comparison stages passed on that assembled release; previous and new
binary digests unchanged. [Evidence archive](ordinary-reference-evidence/next-63ec0006-full-ordinary-logs.tar.gz)
120829 bytes SHA d34dbafac8540109d55621fa5780278c6468767ac5695f4cca7aea71660471bc,
[manifest](ordinary-reference-evidence/next-63ec0006-full-ordinary-logs.json)
183 raw members each independently byte-rechecked. Seven final conditions
remain incomplete; see [checkpoint](final-seven-conditions.md). No stopped
investigation was restarted.


## 2027-01-02 next four-lane ordinary checkpoint

Remote main nonforced updates 24–28:
`47e129d6` complete161 evidence, `be964af6` Go terminal add,
`d7e35ffb` NuGet V3 fixed registration, `0e7b125c` JSONata terminal index,
`6671e395` nested Home Assistant exact PyPI. Remote compares all 0/0
after update. CI391 and CI393 terminal success; CI388 and CI395
long queued at the verified normal updates, CI392 cancelled at an
unchanged held step. Hosted uncompleted checks not counted passed.
No CI workflow, permission, Cargo dependency or acceptance threshold
changed, no stopped scope retried.

- E Go terminal addition: source actual old2→new3 indirect rows,
  6 receipts, checksum8→12; native19+32 Rust/strict/debug and four
  actual/fixed both formats plus prior32 PASS.
- Perf NuGet V3 ordinary unlocked project/tool: source12, eight edits,
  24 lookups, 96 mocked reads; 32/32 Rust, strict/debug, native32
  CLI and prior label34/inventory1/SDK49 pairs PASS. SDK/restore/lock
  held.
- C JSONata terminal canonical index: source9 (5 ordinary, two empty,
  two held), four edits, ten mocked lookups; 40/40 Rust and strict/debug,
  independent nine CLI comparisons PASS.
- A nested Home Assistant one canonical integration manifest:
  independently source10/15 owners/30 lookups/8 manifests11 edits,
  native34 compact+34 full, legacy60/inventory6 PASS. Initial root
  manifest source had the same ordinary updates but native dispatch
  does not support root; its separate raw source fixture and actual
  failure are preserved. AC-05/10 root file-pattern parity remains
  a distinct unimplemented backlog item, exact nested support is not
  root evidence. Also retained initial borrowed-string compile error;
  corrected type-only then separately re-observed nested scope.

Corrected assembled exact candidate `f5d254c4aff415659e168c10e4e109ab7805bea8f34adcb41359dad836213da3`,
production tree `d5f2de5cedc099485f2181a92c0bf1369348ec01620ac91958067eee3765d0c8`.
Fresh targeted83/83+Go19/19, strict all-target/all-feature Clippy2m37,
fmt, docs, capability check and release9m32 PASS; independent complete
169/169 ordinary stages terminal PASS. Binary SHA
e4a9bc17478345b0afe127ad7b1a0467b8d927c68c753394a33313a4c0a3fa1b,
gzip f8eb434e29538d0c8a548c7bba961ef8441471637be3e5c85362b30374b5a5cc,
restored cmp, both current/previous binary hashes remained unchanged.
[Archive](ordinary-reference-evidence/next-f5d254c4-full-ordinary-logs.tar.gz)
129487 bytes SHA 339cfc374a5ef6847934b72a97ddc4a4e60295a266774da1036d72666f3fac06,
[manifest](ordinary-reference-evidence/next-f5d254c4-full-ordinary-logs.json)
196 raw members each independently byte-rechecked, including the two
initial failures. [Seven-condition checkpoint](final-seven-conditions.md)
remains incomplete. Next separate source-only root comparison includes
four unrelated root manifest controls.


## Current-main ordinary distribution/maintenance checkpoint

Independent existing preview packaging/verifier and new positive-only
contributor comparators passed on the current-main 6671e395 exact
source, subsequent main 2c62a970 docs only. Two path-remapped local
package outputs byte-identical, archive SHA6b974aba…, independently
verified seven built/unpacked walkthrough commands, normal versioned
two-provider contract, pinned upstream inventory 4865/4869 &12 routes,
disposable revert and provider inventory PASS. See
[distribution onboarding](distribution-onboarding.md) for all full
hashes, 16-member log archive and remaining gates. This advances
AC-02/06/12/17 ordinary evidence only; final exact main, cross-target/
host reproduction and required real operational gates remain pending.
No external publication, signature, permissions changes, stopped or
negative security tests.


## 2027-01-02 ordinary177 and normal distribution continuation

Nonforced main updates29–35: `2c62a970` whole169 evidence,
`b22ac777` current-main ordinary distribution/contract/upstream,
`e5e07577` Go successive terminal update, `3bf503cf` FVM stable
Linux index, `91c14a28` JSONata JSONC, `1c2c27f1` Home Assistant
plain exact root profile, `aa0ecb84` normal preview switch21 evidence.
Each exact main comparison checked 0/0 afterwards. CI399/402/404/
406/407/410/411 long queued at integration; changed portions
independently verified locally and no actual new failures. These
hosted checks were not counted passed, no workflow, permissions,
thresholds or stopped investigations were modified.

- E fixed subsequent update after adding terminal Go indirect:
  source checksum12→16/7 current receipts, native20+32/strict/debug,
  both formats actual/fixed4 and prior36 all PASS.
- Perf FVM fixed Linux stable source8/5 edits, 16 lookups, raw37/source36,
  stable10, native21, Rust32+selected lib1/strict, prior label23/
  inventory1/NuGet67 pairs PASS.
- C JSONC ordinary source6/4 edits/10 lookup, one current/one empty;
  native41/41 strict/debug, independent6 plus prior JSONata index9 PASS.
- A independently reproduced initially unsupported root Home Assistant
  exact source10/30 previous raw SHA7ca88…, plus four separate ordinary
  unrelated-root extractor controls. New bounded root native34 compact
  +34 full/controls4/old inventory6 PASS. Root label-only previous
  unsupported behavior not parity; the unresolved general root JSON
  layouts/metadata/requirements are explicitly separate.

Assembled exact `751b392818a206cbbf3deb6f70434d6eead1e39c370d87c46c54b5a811210fd0`,
production tree `010fd254ef7ae815ebd454f5eb92abc05b46fe538708acace720a4d4e3e7d9ba`,
fresh targeted121 +Go20 +FVM1, fmt/strict Clippy3m06/doc/capabilities
PASS first attempt. Existing CI-style path-remapped release11m30,
binary c1c55b146046879700943dbeb042d6f2291786bb730fa08e849efb4ca640e601,
gzip aa6c62b90d819bc965bd935ae4dcad4cb4b97d02be1d959e20836d2877a5821f,
restored cmp exact; private existing preview verifier archive SHA
4db670817648ba4dafdfb4688583b8459c08ae3dda46920d34d13b6c26cf6afc
PASS. Complete **177/177** ordinary comparisons exit0; both new and
preceding exact binaries unchanged. [Archive](ordinary-reference-evidence/next-751b3928-full-ordinary-logs.tar.gz)
125994 bytes SHA a4dc809d2c597d843920f08a3be3a2de99d76c4d0116f8d32cb93caa0d7f3a93,
[manifest](ordinary-reference-evidence/next-751b3928-full-ordinary-logs.json)
206 independently byte-checked raw members.

Condition6 distinct actual positive upgrade/rollback21/21 across two
verified previews (old 6671e395 and new exact assembled candidate),
private disposable regular replacement only. Rollback exact old
binary and both archives unchanged, no actual installation, external
publication or failure replay. Existing [distribution onboarding](distribution-onboarding.md)
includes exact proof and remaining scope. All seven final requirements
remain incomplete; see [checkpoint](final-seven-conditions.md).

## Ordinary four-lane assembled185 checkpoint
- E default Go removed requirement still retains explicit old indirect;
  source8→10 checksums/5 receipts, native21+32 strict, actual/fixed4+prior40.
- Perf Paket/Cake source12/24 lookup/8 edits; native35/35 strict, 32 CLI,
  legacy flat34/inventory1/old Cake hold6/project-tools67 actual equality.
- C explicit GitLab coerced numeric levels source8/6 edits/1 alias held,
  native8 strict and independent8 plus legacy warning/patch hold checks.
- A source-backed Home Assistant root/nested layout and inert metadata:
  ten cases/15 owners/30 mocked lookups/11 edits, independent compact34
  and full34, prior inventory6 all PASS.

Exact assembled `504bc30ac6ea30234df2cae8e9c4308ccd9addd00e5d41ac2856318da620e494`,
source `99237543383b36220656e3475073fd07f15ee68f94267d1d048a85aa66d03b78`,
fresh targeted100 + Go21/strict Clippy3m16/fmt/docs/capabilities PASS.
Remapped release10m43; current binary d4b5cbc939a671e06d80e3cfefcbada6a72e3271f5929bcb87cbde02bd4de5a1,
preview archive9aed853ea9afa199b8708d527c3f0db3a5e6d2c1ff582e74d212c360db1415fd,
complete185 ordinary comparison terminal PASS, current/prior binary
digests unchanged. [Archive](ordinary-reference-evidence/next-504bc30a-full-ordinary-logs.tar.gz)
129635 bytes SHA bfa99b7dd672a2ff866be1c1a1dc2d2e90ef2dbf76d468e79a7b7284478633d7,
[manifest](ordinary-reference-evidence/next-504bc30a-full-ordinary-logs.json),
210 members byte compared. Remote FF #41 main de415e7b after CI423 success
and exact main compare 0/0. CI416/417/419/420 cancelled unchanged held
steps; exact local changed scope passed, not those hosted checks. Existing
Reference151 compare and unchanged sandbox ledger test failed; coverage
not updated (667 passed/1 failed/13 ignored). No stopped investigation
repeated; prior historical coverage remains distinct.

Condition6 [independent same-host fresh rebuild](condition6-independent-local-rebuild.md)
verified same exact 751b3928 revision in distinct clone/target and matched
binary/archive/manifest/receipt byte-for-byte. This is not cross-host,
ARM64, actual deployment or approval. All seven final conditions open.
