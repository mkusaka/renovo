# Budget proof target

**Verified individual accounting transitions, fixed-size permit cases, two specific refund interleavings and the full-width sequential two-permit case with a preallocated queue.** The general default-allocation and concurrent-dispatch paths remain open. The standalone harnesses use production code and stay outside the normal Cargo test targets. Unit test success does not imply proof success.

See the [SEC-01 through SEC-10 evidence map](boundaries.md) for the distinct production, model, runtime and open deployment boundaries.

For a manual Linux x86-64 CI run, start with Rustup, curl, GNU coreutils
and tar on an ephemeral runner. The script verifies the pinned archive
digest, installs its matching Rust toolchain in a private directory,
copies the selected production and harness sources and prints their
fingerprints. Pass one or more harness names to share a single toolchain
installation. Without arguments the script runs `single_permit_restoration`.
The Reference workflow selects 18 standard harnesses and a separate preallocated two-job proof. They run sequentially with
a ten-minute timeout per harness and stop on the first failure. The script
cleans its temporary directory on exit. Do not expose deployment credentials
to this job.

```sh
bash verification/kani.sh single_permit_restoration
bash verification/kani.sh held_pair_restoration
bash verification/kani.sh held_triple_restoration
```

The following larger targets require additional resources.

```sh
bash verification/kani.sh small_pair_restoration
bash verification/kani.sh accepted_pair_restoration
bash verification/kani.sh pending_cancellation
```

Run the additional combined harness separately on a high-memory machine.

```sh
bash verification/kani.sh permit_restoration
```

The smaller `single_permit_restoration` harness selects a nonzero 64-bit
capacity and one arbitrary 16-bit amount. It checks admission, rejection,
the queue length, the debit on dispatch and the refund on drop. Its unwind
bound is two.

An independent [full-width single request harness](full_width_single.rs)
uses the default queue constructor and an arbitrary 64-bit request,
nonzero capacity and job identity. It checks the zero-request path,
oversized rejection with the returned identity, exact debit, empty-queue
observations and refund. The same assertions replay 468 concrete cases
around the 16-, 32- and 63-bit boundaries and `u64::MAX` through
`verification/retry_replay.sh`. The local stable Rust replay passed.
The official Kani 0.69.0 / CBMC 6.11.0 run completed with unwind 2:
zero of 788 checks failed, 16 unreachable, one successfully verified
harness, and 19.708685 seconds of verification time. The scheduler was
`4f60a5f2b80e88a3253536b987cb3f163ba9355f2ebae069a84247ea0aa8bd4e`
and the harness
`5e45da8738fc0b757c60cfb94888fd58cdcb4d803156f849ebd2d61ae88263ae`
(SHA-256). This verifies the one-request default queue case, not
multiple dynamic growth allocations or concurrent scheduling.

```sh
bash verification/kani.sh full_width_single_restoration
```

The `held_pair_restoration` harness begins after the first reservation.
Capacity is five units, one actual `Permit` already owns either two or three
units, and the queue is empty. The probe constructs this initial state
directly, including the shared counter. The second job requests the exact
remaining capacity through the production enqueue and dispatch operations.
The probe verifies pending counts, zero availability with both permits live,
the exact first refund and final restoration for either drop order. Kani
selects the initial size and drop order independently, covering four cases
with unwind 2. This proof assumes a valid initial reservation and excludes
the first admission, concurrent execution and larger values.

The `held_triple_restoration` harness starts with two valid reservations
and admits the third through the production FIFO. The capacity and all
three requests are arbitrary positive 64-bit values whose sum of requests
fits the capacity. The proof checks the pending count and the exact
balance before and after dispatch, then after every release for all six
sequential orders. It excludes the initial two admissions, contention
and concurrent releases.

Kani 0.69.0 and CBMC 6.11.0 verified the generalized harness with unwind
2 in 78.61 seconds locally. Zero of 789 checks failed and 16 were
unreachable. Composed source SHA-256 was
`cc6fa42ede293dcc08ef86df5c9c0ab3e91e8ea3f13f66721c76784ab3607e2d`.
The concrete replay covers all ordered positive triples that fit capacities
3 through 12 and two more triples at maximum capacity, in all six orders.

The script appends the [pair](held_pair.rs) or [triple](held_triple.rs)
fragment to a temporary copy of the production module so it can construct
the initial state without expanding the public API. Replay the four pair
and six triple cases with the standard Rust compiler from the repository root.

```sh
mkdir -p target/verification
for name in held_pair held_triple; do
    {
        echo '#![forbid(unsafe_code)]'
        cat src/budget.rs
        echo
        cat "verification/$name.rs"
    } > "target/verification/$name.rs"
    rustc --edition 2024 --test -C link-arg=-fuse-ld=mold \
        "target/verification/$name.rs" -o "target/verification/$name"
    "target/verification/$name"
done
```

The separate `small_pair_restoration` target begins with an empty queue
and enqueues both amounts before dispatching either one. The default solver
and the array-refinement experiment reached the local memory limit. The Z3
experiment reported an overall failure. This full-path target remains
unverified even though its four concrete input cases and the narrower
held-permit proof passed.

The two decomposed harnesses remain unverified with the default allocation. See the two-slot results below. Both use unwind 2. Each assumes two nonzero
16-bit requests with an arbitrary 64-bit capacity. The
`accepted_pair_restoration` case requires that both reservations fit at
once, then checks both possible release orders. The `pending_cancellation`
case requires that each request fits on its own while the sum exceeds
capacity. The second request must wait, then be removable without releasing
bytes held by the first.

The larger `permit_restoration` harness selects a nonzero 64-bit capacity and up to two arbitrary 64-bit reservation sizes. Zero sizes cannot form a reservation. Assertions cover rejection of oversized jobs, deferred dispatch when capacity is occupied, cancellation of pending work, both sequential permit drop orders, and final restoration of the full budget. The unwind bound is eight. Any unwinding failure, unsupported library operation or incomplete run leaves this target unverified.

The restoration models above have one dispatcher and no concurrent interleavings. Among these models only the fixed triple case reaches three live permits. Separate harnesses below inject a worker refund during admission or cancellation. None cover process crashes, leaked permits, OS resource enforcement, or whether estimated bytes match a worker's actual memory use. Record the verifier version, source revision and complete result before marking a target verified.

## Reproducibility

The standalone Linux x86-64 run used the [Kani 0.69.0 release](https://github.com/model-checking/kani/releases/tag/kani-0.69.0)
archive `kani-0.69.0-x86_64-unknown-linux-gnu.tar.gz`. Its SHA-256 was
`1e1085ea784c153027bc0160b37fc530efbebad31751158f2a8063684de23e35`.
The archive specifies Rust beta-2026-12-22, rustc 1.102.0-beta.1
(`0330530c0`), and bundles CBMC 6.11.0. Kani treats atomic operations as
sequential and warned about unsupported constructs in the standard library.
Retain all default safety and unwinding assertions. Any reachable unsupported
operation, failed check or timeout prevents a successful proof.

On 2026-12-29, the standalone driver verified
`single_permit_restoration` at unwind 2. Kani reported 0 of 765 checks
failed, 16 unreachable, one successfully verified harness and zero failed
harnesses. The reported verification time was 50.86 seconds in the rerun with all four harnesses present. The result
covers the sequential model only. The source fingerprints identify the
exact inputs of this run.

| Input | SHA-256 |
| --- | --- |
| `verification/kani.rs` | `9e88c547b1f65cc0d040a2f22fcc18e8b0f2b7483e053799def32012b41f669d` |
| `src/budget.rs` | `dc400ca601507c050bdf72317f77828061c76983703f440921b881e5acc4a95f` |

On the same date, `held_pair_restoration` completed with the default
solver and unwind 2. Kani reported 0 of 785 checks failed, 16 unreachable,
one successfully verified harness, zero failed harnesses and 39.25 seconds
of verification time. A fresh end-to-end run of the pinned shell script
confirmed the same check counts in 50.75 seconds of verification time.
The proof fragment SHA-256 was
`2f5525f063a7a1c3c0f3cd793dc15d5c7c52fe10d025aa74ada515f69eb4211f`.
The composed crate SHA-256 was
`68dbff11943069e841c7b6b958a7e473eed60b6e409aa8a893cb6b21f13e5af8`.
The scheduler source was identical to the single-permit run.

On 2026-12-29, the same standalone Kani toolchain and scheduler source
verified the earlier fixed-size `held_triple_restoration` with the default solver and unwind 2.
The verifier reported 0 of 781 checks failed, 16 unreachable, one verified
harness, zero failed harnesses and 26.81 seconds of verification time.
The fragment SHA-256 was
`bec5e5af19fa5e27bb32c13f3b620799927e70c9f3e2c87d9b76183236d956d1`.
The composed crate SHA-256 was
`26b5c0cc0796da42335568145b943ee63c7dbf50e7c01b2f9ad3e6359b281c86`.
The Rust replay passed for all six release orders.

An initial two-permit run at unwind 8 reached postprocessing but exceeded a three-minute
local wall-clock budget. The verifier had generated 7,036 verification
conditions before simplification. A second experimental run at unwind 2 exhausted a 3,000,000 KiB
virtual memory allowance during CBMC verification. Neither attempt verified
the two-permit target. The checked-in two-permit harness retains unwind 8.
Run it on a higher-memory runner with time and resource monitoring. Only
record a successful result if the exact harness completed with all required
checks.

The first decomposed runs used the default solver and a 3,250,000 KiB
virtual memory limit. CBMC exhausted the allowance on
`accepted_pair_restoration`. For `pending_cancellation`, Kani printed a
partial 0-of-912 check summary followed by an overall failure. The explicit
failure is authoritative. Retrying both decomposed harnesses with MiniSat and
3,650,000 KiB reached propositional reduction and exhausted memory again.

## Concrete proof-harness replay

The two-permit symbolic harness and this deterministic replay call the same assertion
function with production scheduler and permit types. The replay covers
50,460 inputs across 30 nonzero capacities, 29 choices for each 64-bit
amount and both release orders. Values straddle the 16-, 32- and 63-bit
boundaries. The largest pairs overflow a 64-bit sum. The expected
admission condition subtracts the first accepted request before comparing
the second. The assertions check both job identities and final refunds. This finite sample cannot establish
the symbolic result. It also runs the scheduler's existing unit tests.

```sh
mkdir -p target/verification
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/kani.rs -o target/verification/restoration
target/verification/restoration
```

The regular retry script runs this concrete check with the default queue.
The preallocated Kani run checks the same assertions with a two-slot queue.
The earlier symbolic result for 16-bit inputs does not cover the enlarged
domain; the full-width preallocated hosted result is recorded below.
The default-allocation path remains open.

## Bounded concurrency and mutation checks

The following checks use the normal Rust compiler, Python 3 and mold. They do
not require Kani or extra crate dependencies. Run from the repository root.

```sh
RUSTFLAGS="-C link-arg=-fuse-ld=mold" cargo nextest run --locked --test scheduler_interleavings --test budget_concurrency --test fuzz_smoke
python3 -B scripts/mutate_budget.py
python3 -B scripts/mutate_dispatch.py
python3 -B scripts/mutate_output.py
```

The scheduler test enumerates 60 operation orders. Two workers release
reservations, the dispatcher cancels one pending job, and the dispatcher polls
twice. A separate FIFO model checks every step. A second test starts two
worker releases and one independent admission at a common barrier for 16 rounds.
The barrier test samples real concurrency.

The [contended admission test](../tests/budget_concurrency.rs) adds 108
schedules with two live worker threads holding two and five units of a
seven-unit budget. Queued jobs request six, three and one unit. Each worker
releases its permit at one of six points. It can finish before cancellation,
inside one of the three predicate calls, at a barrier racing the next
dispatch, or after that dispatch. The dispatcher cancels each of the three
jobs in turn across the schedules. Channels enforce worker completion
inside the selected predicate call. No elapsed-time assumption controls
the release order.

At the barrier, dispatch must succeed if the head already fits and must
wait if even all racing refunds would leave too little capacity. Either
outcome is legal between these bounds. The test checks exact availability
after worker acknowledgements, FIFO order, queue length, retries and full
restoration. A local Rust replay passed all 108 schedules on 2026-12-29.
The test enumerates the phase assignments. The OS selects the order within
a race. These tests do not enumerate individual atomic instruction
orderings or weak memory behaviors.

Each campaign verifies its baseline first, compiles each mutation as a
separate module and runs its test set independently. A missing or ambiguous
source anchor, compile error, timeout, failed baseline, missing test result
or surviving mutation fails the command. No campaign edits production files.

- The budget campaign mutates 16 scheduler decisions covering queue length,
  FIFO order, admission limits, cancellation, debit and release accounting.
  A full-width case fills the budget with two permits, cancels the middle
  queued request and retries a blocked maximum-size job. It checks high
  bits in the request, debit and refund, and cancellation past the head.
  It runs the scheduler's existing production unit tests against each variant.
- The dispatch campaign uses the checked-in Cargo.lock in an isolated copy
  of the crate and requires the dependencies to be cached locally. It builds
  offline, reusing the Cargo target directory. Eleven variants change schema
  checks, worker limits, empty-batch handling, manifest paths and identity,
  memory charging, or the 128-job boundary. The dedicated
  [preflight tests](dispatch_preflight.rs) use an injected callback and count
  invocations. A rejected request must not start a worker, including when
  the invalid job occurs late. The campaign never launches Podman.
- The [output campaign](../scripts/mutate_output.py) extracts the production
  cancellation and append functions, the atomic counter and the error type.
  One standalone `rustc --test` invocation links the baseline and 14 variants
  with mold. No Cargo build or Podman service is required. The replay and
  control-operation tests must detect changes to exact byte boundaries,
  failed debits, retained prefixes, error classification and cancellation.

The local baseline tests passed. All 12 scheduler, 11 dispatch and 14
output mutants were detected. These mutations are selected examples.
They do not measure repository-wide mutation coverage.

The manifest smoke test shares the libFuzzer callback in
`fuzz/manifest_input.rs`. It checks five synthetic seeds and all single-byte
deletions, prefix truncations and six byte substitutions per offset. See
[the fuzzing instructions](../fuzz/README.md) for coverage-guided runs.

## Local coverage-guided campaign

On 2026-12-29, the manifest target completed two bounded libFuzzer runs with
no reported crashes. The first used five synthetic documents for npm, Cargo,
Bundler, Docker and GitHub Actions. The second retained the first run's
generated corpus. Both used a 4,096-byte input limit, ten seconds per input
and a 384 MiB RSS limit. The final corpus contained 123 inputs.

| Seed | Executions | Coverage counters reached | Features | Reported RSS |
| --- | ---: | ---: | ---: | ---: |
| 41073 | 2,048 | 1,165 | 2,543 | 36 MiB |
| 41074 | 16,384 | 1,215 | 3,451 | 36 MiB |

The local build used the locked `libfuzzer-sys` 0.4.13 dependency, Ohm Rust
and mold. LLVM sanitizer coverage instrumented the Renovo library and manifest
target with inline 8-bit counters, PC tables and comparison tracing. The
binary reported 47,599 counters. This run did not enable AddressSanitizer or
instrument third-party dependencies. libFuzzer reported missing sanitizer
crash reporting hooks. These statistics describe those two binary executions
only. They give no source-line coverage or memory-safety guarantee.

### Registry page campaign

On 2026-12-29, two further libFuzzer runs each started from the 88 synthetic
pages in the registry matrix. Both completed without a reported crash.
The first build instrumented just the registry module and callback. The
second instrumented the whole library and callback. Both exercised scoped
and unscoped normalization with a 4,096-byte input cap, ten seconds per
input and a 384 MiB RSS cap. The same sanitizer limitations apply. These
two binaries have different counter layouts, so their coverage numbers
cannot be combined.

| Build | Seed | Executions | Counters reached | Features | Reported RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| Registry only | 51203 | 32,768 | 2,579 | 6,750 | 29 MiB |
| Whole library | 51204 | 32,768 | 2,452 | 6,153 | 37 MiB |

See [registry seed generation and replay](../fuzz/README.md#registry-responses).
No private data, live endpoints, HTTP transport or executable package code
participated in these parser runs.

## Production source coverage

The reference job exports LLVM coverage with Cargo and checks the Rust files
inside `src` using `scripts/coverage_gate.py`. The gate sums counters across
files before comparing against 85 percent of lines and functions and 80 percent
of regions. The [hosted baseline](https://github.com/mkusaka/renovo/actions/runs/52708682995/job/163125265623)
measured 90.64 percent of lines, 92.65 percent of functions and 87.20 percent
of regions. Require nonzero covered lines for the CLI, planner, budget,
isolation, dispatch, lockfile, workspace, provider, publisher and SCM entry
modules. Duplicate paths, malformed counters and empty reports fail the job. Only aggregate counters enter the job summary.
This signal includes inline tests compiled into those files.

## Symbolic admission and refund accounting

The decomposed checks also cover arbitrary nonzero 64-bit reservations.
Run both with a single toolchain installation.

```sh
bash verification/kani.sh held_admission refund_accounting
```

The probes use the unchanged production scheduler, with the same standalone
Kani 0.69.0 and CBMC 6.11.0 toolchain and unwind bound 2 as the held-pair
test. Results on 2026-12-29 follow.

| Harness | Failed checks | Unreachable | Verification time |
|---|---:|---:|---:|
| held_admission | 0 of 787 | 14 | 42.12 s |
| refund_accounting | 0 of 264 | 2 | 4.42 s |

The admission probe starts with one held reservation, including exhausted
capacity, and a second request that fits the total capacity. It checks the
FIFO head remains pending when free space is insufficient, the exact charge
on success and restoration after dropping the second permit before the first.
The refund probe starts with two live reservations whose sum fits the capacity.
It checks the intermediate balance and exact restoration in either release
order, including states with unused capacity. Neither proof models a concurrent
instruction interleaving or proves reachability through two complete dispatches.

Composed crate digests in table order are
`426a856155841020fdce80a1515d6d7575c6ed55fb58daa8012dcd4951755b0e`
and `aabfaf28804c90532e40e144ec4f2ef2ed0b3435258f6d0569483db199e95b33`.

## Retrying a blocked job with another permit still held

```sh
bash verification/kani.sh blocked_retry
```

The [retry harness](retry.rs) starts from two valid live reservations
of two and four units with capacity eight. A request for three or six
units enters the queue but cannot dispatch. An additional request for
`u64::MAX` must be rejected without disturbing that queue or the balance.
Dropping the four-unit reservation admits the original request while the
two-unit permit remains live. Kani checks the partial fit and exact fit,
then both subsequent release orders and every intermediate balance.

On 2026-12-29 the standalone Kani 0.69.0 / CBMC 6.11.0 run at unwind 2
completed in 17.59 seconds of verification time. The result was zero of
808 checks failed, 16 unreachable and one verified harness. The composed
crate SHA-256 was
`24e55e58d099f87e81a5cfb68a0e887e5b3ac827bb4ef61d3738c43a1c9e9e89`.
An earlier arbitrary 64-bit trial exhausted the 1,950,000 KiB virtual
memory allowance. The verified model assumes valid initial reservations
and sequential events. It does not prove the arbitrary-size case or a
thread interleaving.

The same assertions passed in 2,010 concrete cases with Ohm Rust and
mold. Reuse the Rust replay loop above with `name=retry`. It enumerates all
eligible amounts for capacities 2 through 12 and four large boundary cases
at `u64::MAX - 1`, each in both final release orders.

## Cancelling one of two jobs behind a held permit

```sh
bash verification/kani.sh blocked_cancellation
```

A [separate harness](blocked_cancel.rs) constructs a valid queue with
capacity five, three units held, a blocked three-unit head and a two-unit
successor. It first checks that the scheduler refuses to bypass the head.
Cancelling either job must leave exactly one queued job and preserve the
balance. Cancelling the head admits the successor and consumes the two
available units. Cancelling the successor leaves the original head blocked
and intact. The model checks all refunds in both cases. It assumes the
starting state and covers sequential scheduler calls, including the
production queue compaction. It excludes concurrent drops and admission
of the initial jobs.

On 2026-12-29 both concrete cases passed with Ohm Rust and mold.
Standalone Kani 0.69.0 and CBMC 6.11.0 at unwind 3 verified one harness
with zero of 841 checks failed and 17 unreachable in 37.87 seconds of
verification time. The composed crate SHA-256 was
`b69a2b98305a0d967378aeb673f80a44069b8a51ba5b05d06e2c57be695e3d61`.

## Full-width retry transitions

The [three-step argument](retry-notes.md) covers full-width amounts within
the blocked-retry preconditions. The scheduler proof for the fixed example
remains available. A single solver run for arbitrary amounts is still open.

```sh
bash verification/kani.sh retry_first retry_release retry_finish
bash verification/retry_replay.sh
```

The replay compiles all three transcripts beside the unsplit implementation,
the conservation model and both refund interleavings in one disposable
crate. With Ohm Rust and mold all eleven tests passed.
The boundary regression compares the same expected balance equations
across 540 executions of the unsplit path and its constituent stages.
It covers both release orders and capacities around 16, 32 and 63 bits,
up to `u64::MAX - 1`. Some endpoints coincide for small capacities.

## Shared artifact output cap

Run these checks on Linux with the same pinned Kani setup as above.

```sh
bash verification/kani.sh stream_claims
cargo test --locked --lib bounded_output_interleavings
cargo test --locked --lib concurrent_streams_share_a_single_cumulative_output_limit
```

[stream_claims.rs](stream_claims.rs) imports the production atomic claim
function directly. The initial balance may follow any valid prefix of
charges from two streams. Their sum is widened before checking it against
the original 64-bit capacity. For two arbitrary subsequent requests it
checks both decisions, the intermediate balance and conservation of the
original capacity including prior charges. A zero-sized second request
also covers a single transition from an arbitrary valid state.
This includes a second in-flight read after rejection of the first.
Local Kani 0.69.0 and CBMC 6.11.0 reported zero failures across 148 checks
(one unreachable) with unwind three. Kani models atomics sequentially.
The requests can represent either order of successful atomic updates.
This establishes accounting in that model and does not verify memory
ordering, retries under contention or thread progress.

The deterministic Rust [replay](../src/sandbox/supervisor/unix/output_replay.rs)
calls the production cancellation check and chunk append functions. Two
streams read chunks of sizes (1, 3) and (2, 1). Each has two pre-read checks,
two append attempts and one final check. A finished stream skips its
remaining steps. The 252 order-preserving schedules, 12 external cancellation
choices (11 boundaries or none), eight byte capacities and four pairs of
per-stream limits give 96,768 cases. Every step checks retained prefixes,
remaining bytes and the cancellation flag. A rejected read must append
nothing, consume no quota and cancel the batch. A read already past its
check may still debit its bytes after cancellation. The next check must
reject it. The replay treats each append as one step and excludes internal
races between a failed claim and cancellation publication.

The Linux subprocess test runs two concurrent 128 KiB streams through
the actual socket loop, at exact capacity and one byte short. It passed
eight additional local repetitions. These checks measure logical output
bytes. They do not bound allocator capacity, socket buffers or resident
memory.

## One-step conservation with arbitrary outstanding reservations

Run `bash verification/kani.sh reservation_conservation`. Kani 0.69.0
reported zero failed checks out of 811 (14 unreachable) in 34.04 seconds
on the local run. The standalone harness appends the production scheduler
and uses its actual enqueue, dispatch and permit destructor.

Start with a positive 64-bit capacity C and a sum H of all live reservations
between zero and C. The available balance is C minus H. The initial empty
scheduler has H equal to zero. An arbitrary positive request Q has three
outcomes. An oversized request is rejected, a blocked head stays queued,
and an admitted head holds Q against the same counter. The latter changes
the balance to C minus (H plus Q). A release of any selected live permit
of size Q at most H changes the balance to C minus (H minus Q). These
steps preserve the invariant for sequential histories by induction, with
no fixed bound on how many reservations the sum represents.

The admission step starts with an empty pending queue and checks the one
new head. The refund step assumes the selected permit is genuinely live.
This argument concerns the accounting transitions. It does not prove
arbitrary queue layouts, concurrent atomic schedules, process cleanup or
a bound on resident memory. The fixed interleavings and queue mutation
checks exercise separate properties.

### Refund between the admission check and debit

The `refund_before_debit` harness inserts one or two production permit drops after
the head request passes the availability check, before subtraction.
It selects arbitrary 64-bit values for capacity, unrelated reservations,
the total refund and a fitting positive request. A symbolic positive
first refund can consume the entire sum or leave a positive remainder
for a second worker. The harness checks the running balance after each
drop and after the new debit. Dropping the new permit then leaves only the
unrelated reservations. This covers the specified ordering of the
atomic operations, excluding weak-memory and thread scheduling behavior.
The production dispatch closure is empty and statically dispatched.

Kani 0.69.0 reported zero failures out of 852 checks (16 unreachable)
in 80.45 seconds locally. The separate Rust replay exercises both
one-worker and two-worker returns at the 64-bit boundary.

### Worker refund during cancellation of a blocked FIFO head

```sh
bash verification/retry_replay.sh
bash verification/kani.sh refund_during_cancellation
```

[The cancellation harness](cancel_refund.rs) starts with arbitrary positive
64-bit capacity C, unrelated reservations H and a worker returning R.
It assumes H is less than C and 0 < R ≤ C − H. The queue holds a
capacity-sized head and one valid successor of arbitrary size Q. Before
the release, the head cannot fit because only C − H − R units are free.

The dispatcher cancels the head using the production queue traversal.
While examining the successor, a production permit drop returns R. After
compaction the sole remaining request must be the unchanged successor
and the available budget must equal C − H. Dispatch must succeed exactly
when Q ≤ C − H. A blocked successor stays queued. An admitted successor
must be charged once against the original counter. Its release must
restore C − H without refunding unrelated workers.

The proof fixes the order of that single concurrent refund relative to the
traversal. It assumes a valid initial reservation and a two-element queue.
It does not model weak-memory behavior, arbitrary thread schedules or
process termination. The threaded `budget_concurrency` tests cover
different release points with concrete inputs.

On 2026-12-29 Kani 0.69.0 with CBMC 6.11.0 and unwind 3 verified the
production scheduler at SHA-256
`f79e56492225368061ce3d260dde23598606cd36c0867e394cf7eb2dae355c69`.
Zero of 881 checks failed, 17 were unreachable and verification took
24.05 seconds. The standalone Ohm Rust replay checked 3,367 combinations
for capacities 1 through 12 and three cases at `u64::MAX`.


### Dispatch output mutations

The dispatch campaign now checks returned lock paths and the cumulative
32 MiB batch cap in addition to the initial admission checks. A serial
three-job fixture first consumes all but one byte. The final two results
either fill the remaining byte exactly or exceed the limit by one.
A second fixture returns an unexpected path before a pending job.
Both error cases must withhold the complete output and release all permits.
The local production baseline passed and all 15 targeted mutations were
detected, including ignoring the path, refusing the last byte, forgetting
earlier results and counting accepted jobs twice.

## Two-slot FIFO allocation

The dispatcher now checks the number of partitions before allocating its
queue and reserves that many slots. This separates queue growth from the
already bounded admission operation. The public default constructor still
starts empty. The standalone Kani driver accepts a separate mode for the
two-job production allocation. It changes only the constructor in the
disposable copy. The same numeric types, assumptions, drop orders and assertions apply.
The combined preallocated case overrides the source unwind bound as described below.

```sh
bash verification/kani.sh --preallocate-pair pending_cancellation accepted_pair_restoration
bash verification/kani.sh --preallocate-pair permit_restoration
```

The earlier hosted default-allocation runs for cancellation and combined
restoration ended with runner shutdown signals before any proof result.
The logs do not establish the cause. Local Kani 0.69.0 and CBMC 6.11.0
with the preallocated queue and a 1,500,000 KiB virtual memory ceiling
reported the following on 2026-12-29 UTC.

| Harness | Failed / total | Unreachable | Verification seconds |
| --- | --- | ---: | ---: |
| pending_cancellation | 0 / 916 | 30 | 71.44 |
| accepted_pair_restoration | 0 / 769 | 17 | 69.11 |

Scheduler SHA-256 was
`a5c0c6025922905ba1c449f0501fe29b6de25feb2a12421c7d35006d7375bcf1`.
The prepared harness SHA-256 was
`a5c1e1ec77e7f6c7fa1cf56f5aa159e2e8d03c5fa88f43c1e46a33b17822448a`.
These results apply to the two-slot allocation. They do not prove
the original growth path. All 15 dispatch mutations remained detectable
after the batch-size check moved ahead of queue creation.

The earlier combined preallocated harness with 16-bit amounts passed with an explicit
`--unwind 2` and 2,250,000 KiB virtual memory ceiling in 87.02 seconds.
Of 929 checks, zero failed and 29 were unreachable. Both retain-loop
unwinding assertions reported success. This case can have two live
permits, but at most one queued entry during cancellation. The two-slot
mode now supplies that bound for the combined harness. The larger
default bound of eight exhausted memory locally at both 1,500,000
and 2,250,000 KiB. This result neither removes the checks on unwinding
nor establishes behavior under arbitrary concurrent dispatch.

The [2026-12-31 hosted reference job](https://github.com/mkusaka/renovo/actions/runs/52924153837/job/163851118804)
then completed the full-width combined preallocated proof on main
`2b7354e1`. Kani 0.69.0 and CBMC 6.11.0 used the same two-slot constructor
and explicit unwind 2 without removing unwinding assertions. The solver
reported zero of 931 checks failed, 29 unreachable, one verified harness,
and 13.65849 seconds of verification time. The exact inputs were:

| Prepared input | SHA-256 |
| --- | --- |
| Production scheduler | `4f60a5f2b80e88a3253536b987cb3f163ba9355f2ebae069a84247ea0aa8bd4e` |
| Harness after the preallocation substitution | `5fd415ba1e911230b6baa8a90cd2043591ebb660282c92ddb0a698f0fb03c89b` |

Both digests were independently reproduced from candidate `57176f60`.
This closes the full-width sequential two-permit case for that
preallocated path, not the default queue's dynamic growth, arbitrary
concurrent dispatcher histories or physical resource enforcement.

### Dispatch authorization boundary

The authorization campaign introduced three variants, bringing its
total to 18 in addition to the baseline. A missing final manifest must prevent the authorization
callback. With both manifests available a denial must reach the caller
once, preserving the error and leaving the counters and worker count at
zero. The isolated copies exercise skipped authorization, ignored denial
and replacement of a denial with a generic worker error. This is a check
of callback ordering and error propagation. The private TLS integration
tests separately cover selection and use of registry credentials.

### Dispatch input accounting

Three additional variants exercise previous lock accounting, cumulative
debits across jobs and admission at the exact 16 MiB limit. The campaign
now builds 21 mutations plus a baseline. The input fixture uses the
production `renovo::sandbox::worker_input_bytes` helper in the isolated
Cargo copy. Three manifests and two previous locks fill the allowance.
A one-byte excess must fail before authorization and leave all counters
at zero. This checks the actual dependency on the sandbox input validator
without a stub or a Podman launch.

The standalone Kani harnesses and `retry_replay.sh` use the scheduler
source directly. The stream claim harness uses the isolated atomic
counter. None compiles the Cargo dispatch layer or establishes that the
whole input admission path has been model checked.

### Shared supervisor capacity

Run `bash verification/retry_replay.sh` to include the
[three-batch replay](supervisor_replay.rs). The script extracts the
production `SupervisorBudget` state, reservation method and permit
destructor from `src/dispatch.rs`. It fails if it cannot locate the
dispatcher boundary. No worker, policy or registry is involved.

The replay enumerates all 90 orders of three labeled reservation and
release pairs. A refused reservation leaves its release as a no-op.
Six cost vectors give 540 histories and 3,240 checks after individual
events. An independent `u128` sum covers exact fills, oversubscription,
the 32-bit boundary and requests whose combined cost exceeds `u64::MAX`.
A second test starts three threads together for each vector. All granted
permits stay live until the parent inspects the decisions. No rejected
request may fit the final remainder, and dropping the permits must restore
the full budget.

Both tests passed locally with Ohm and mold. Run
`python3 -B scripts/mutate_budget.py` to exercise the same production
fragment in a separate campaign. The eight variants refuse an exact
fill, wrap or saturate an overdraw, narrow the request or initial
capacity to 32 bits, refund one unit too few or too many, or overwrite
the remaining balance on return. All eight were detected locally.
The driver requires a passing baseline, an identical inventory for
each variant and at least one failed test for each change. A compiler
error or process termination cannot satisfy the gate. These checks
do not exhaust atomic interleavings or establish host memory limits.

#### Symbolic supervisor arithmetic

The [SMT-LIB model](supervisor.smt2) uses 64-bit bit vectors for the
shared counter, live reservations and each positive request. It compares
sums after widening both operands to 65 bits. In particular, two requests
may each fit the original balance while their sum exceeds `u64::MAX`.
An individual request may also exceed the entire configured budget.

Run from the repository root with Z3 on PATH. An `unknown` result fails
the check. Allow time for all six counterexample queries.

```sh
answers=$(z3 -smt2 verification/supervisor.smt2) &&
  test "$answers" = "$(printf 'unsat\n%.0s' 1 2 3 4 5 6; printf 'sat\n%.0s' 1 2 3 4 5 6)"
```

Z3 4.13.3 via its local SMT-LIB API returned six `unsat` results, then
six `sat` results. The first four queries check initialization, debit,
refusal and refund. Together they preserve the mathematical sum of
free and held capacity for each modeled transition. The next two check
exact admission of two competing claims in either order and commutation
of a fitting debit with an unrelated refund. The controls witness a full
maximum-sized claim, an oversized refusal, a successful retry after a
refund, a stale decision that would overcommit, a duplicate refund that
would wrap, and a wrapped sum that would admit too much.

The mapping assumes `SupervisorBudget::reserve` applies `checked_sub`
to the value at each successful atomic update, with retries rechecking
the new balance. A refusal concerns only the observed balance. A later
refund may allow the same request. `BatchPermit::drop` returns a genuine
outstanding amount exactly once. Aggregate arithmetic cannot establish
permit identity, Rust memory ordering, fairness, or eventual cleanup.
The model is maintained by hand. The runtime replay above exercises
the corresponding Rust implementation independently.

### Pending cancellation after queue rotation

The scheduler unit suite advances an eight-entry queue by zero through
seven positions while keeping each dispatched permit alive. It exercises
all 256 cancellation masks at each offset. It checks callback order and
multiplicity, retained job identity, remaining capacity at cancellation and
after dispatch, and the final refund after dropping all permits. Jobs have
equal costs so a wrong identity cannot hide behind the accounting checks.

Two mutation controls invoke the predicate twice on survivors or rotate
the retained queue by one position. This bounded runtime test covers 2,048
histories on the real queue. It does not model arbitrary concurrency.

### Concurrent refund histories

The standalone retry replay includes a concrete two-thread refund test.
It drives 2,048 deterministic enqueue rounds for each of five capacities
from 1 through the unsigned 64-bit limit. Cancellation, the queue of
accepted costs and the identities of live permits are tracked separately
from the scheduler. Up to two permits per round move to independent
worker threads before the dispatcher tries the oldest queued request.

A refusal is legal only if the request was too large before the refunds.
An admission must be affordable after all submitted refunds, even when
they race the dispatch. After both acknowledgements, available capacity
must equal the exact balance. The test drains every remaining entry in
order and checks the final capacity. The input generator has a fixed seed
but the thread order is uncontrolled. This is a bounded runtime check,
not a proof of fairness or all possible interleavings.

### Worker frame mutation coverage

The output campaign also compiles the production worker frame validator
in a separate disposable Rust crate. The byte cap and function are
extracted with unique source anchors. The tests pin the maximum to
8 MiB for each input, distinguish an optional empty lock from a missing
manifest, count multibyte UTF-8 independently of character counts, and
reject NULs at the start, middle and end of either input.

The local Ohm replay detected all 12 input mutations and all 14 output
mutations. Each campaign first requires an unmodified successful run
and checks the same test inventory for every variant. A build error,
timeout or unrelated process failure cannot count as detection.

### Refunds across an arbitrary check-to-debit window

[The SMT-LIB model](refund_window.smt2) checks a separate arithmetic
invariant for `Scheduler::dispatch_inner` and `Permit::drop`. It adds a
pending debit to the sequential conservation argument. At most one
head can have passed its availability check without a corresponding
subtraction, because dispatch requires exclusive access to the scheduler.

Let F be free capacity, H the sum held by live permits, P the amount
checked but not yet debited, and C the configured capacity. Require
`F + H = C` and `0 <= P <= F <= C`. A check can reserve only a head
that fits the observed free count. A permit refund increases F by the
same amount it removes from H and preserves P. A debit transfers P
from F to H and clears P. Thus any finite number of genuine refunds
between check and subtraction preserves the invariant. The model uses
unbounded integer arithmetic with explicit unsigned 64-bit bounds, so
an overflow cannot silently produce an admissible balance.

The model assumes an observation no greater than the current free
count, single-dispatcher access and a refund backed by a live permit.
This corresponds to a counter with only increments since the dispatcher's
last debit. The solver does not verify Rust atomic semantics, queue order,
destructors, progress or the mapping from source to this model. Use the
Kani harnesses and runtime histories above as independent checks.

Run from the repository root with Z3 on PATH.

```sh
result=$(z3 -smt2 verification/refund_window.smt2) &&
  test "$result" = "$(printf 'unsat\n%.0s' 1 2 3 4; printf 'sat\n%.0s' 1 2 3 4)"
```

Z3 4.13.3 via its local SMT-LIB API returned four unsatisfiable
counterexample queries for initialization, check, refund and debit.
The four satisfiable controls witnessed a real overlap in the model,
a second dispatcher's overcommit, a repeated refund exceeding capacity
and an observation older than the last debit admitting too much.

The companion [two-thread replay](refund_window.rs) runs the production
dispatch hook with eight real permits weighted by distinct powers of two.
For capacities 256 and `u64::MAX`, it enumerates all 256 subsets to return
after the check. Two workers acknowledge each drop before the subtotal
is read. The unique subtotal identifies the exact subset that returned.
The test checks the new debit, the blocked next head, all remaining
refunds, a final full-capacity dispatch and restoration. The workers may
run in either order. The 512 cases enumerate sets, not all orderings.

The scheduler mutation driver runs this test separately against the
unchanged budget module and two altered operations. One variant overwrites
concurrent refunds using a balance read before the callback. The other
moves the subtraction ahead of the observation window. The latter checks
the test hook's placement as well as the observed balances. Both were
detected after the unmodified case passed. All 18 earlier scheduler
mutations remained detectable in their own unit-test campaign.

### Encoded batch size

Run `bash verification/kani.sh encoded_budget` on the same disposable
Linux toolchain as the queue proofs. The harness imports the production
counter. Given any limit and a valid number of bytes already charged,
it compares two arbitrary write lengths against a wider integer model.
Acceptance must charge the full amount. Refusal must leave the remaining
budget unchanged, including for a subsequent attempt. This targets the
accounting step and does not model the serializer or filesystem.

A local Rust test ran 2,304 combinations including zero, the 32 MiB
limit and the largest machine word. The output mutation campaign
also runs [a split-write replay](encoded_frame.rs) over the
[production writer](../src/lockfile/batch/encoded.rs). All eight
mutations were detected, including a short return and a flush that
restored credit. The separate Kani result requires a hosted run.

### FIFO order across cancellation

Run `bash verification/models.sh` with Z3 to check all listed model files.
The [rank model](fifo_rank.smt2) tracks any two pending survivors.
Enqueue preserves their ranks. A successful dispatch shifts both ranks
by one if neither was removed. A stable cancellation subtracts the
number removed before each witness. Failed dispatch and permit drops
leave ranks unchanged. The strict rank order is inductive for any finite
sequence of those transitions, without a bound on the queue length.

This statement assumes a single queue owner and stable filtering. It
does not verify the standard library implementation or thread scheduling.
The [runtime replay](queue_history.rs) checks each of the 28 pairs from
eight jobs with a permit returned at each of eight predicate visits.
An unaffordable seven-unit survivor blocks a one-unit successor until
another permit drops. The test checks the exact refund after each drop.

### Dispatch bound for a surviving job

The [progress model](fifo_progress.smt2) counts successful dispatches
ahead of an accepted job. Its initial zero-based rank always equals the
sum of its current rank, dispatched predecessors and cancelled predecessors.
Consequently at most the initial rank of other jobs can be dispatched
while the job stays queued. When the dispatcher observes all refunds, any accepted head
fits on the next attempt. Repeated failed polls have no bound if a permit
is retained. The argument assumes a single owner, stable cancellation and
append-only admission. It gives no elapsed-time or thread fairness guarantee.

The [concrete replay](dispatch_bound.rs) runs all 511 cancellation masks for queues with zero
through eight predecessors. It adds a smaller job at each attempt, removes
at most one selected predecessor per pass, holds an outstanding permit
until a failed attempt, then refunds and retries. It checks the accounting
identity at dispatch, the number of waiting successors and final capacity.

The dispatch-bound mutation campaign checks five faults against that
single replay. They dispatch the last job, prepend new arrivals, rotate
survivors, cancel all jobs, or choose a smaller affordable tail when
the head cannot fit. The last change preserves the capacity limit but
violates the FIFO admission policy. The replay requires a failed attempt
before the outstanding reservation is returned.

### Stalls in a closed dispatch batch

The [batch model](batch_stalls.smt2) bounds the supervisor's budget
stalls by the number of jobs minus one. It applies to a nonempty,
prevalidated batch. No new arrivals are permitted. One iteration admits
a prefix until cancellation, a full worker pool, an empty queue or an
unaffordable head. Only the last case counts as a stall. It requires
both a running job holding capacity and another job waiting. A successful
iteration then consumes exactly one completion. The sum of waiting and
running jobs decreases by one. The bound also holds at the point of a
stall before an error exits the loop. It assumes workers return for
progress and places no bound on wall time.

The [mutation driver](dispatch_preflight.rs) exercises the production
loop with equal charges, varying slot counts and capacities. With one
slot, a full pool never counts as a stall. With several slots but room
for just one charge, every job except the last causes one stall before
its completion. The campaign injects missing, doubled and empty-queue
stall counts.
## Approval retirement

`approval_window.smt2` models serialized transitions within one dashboard
window, using one bit per distinct group identity in a fixed domain of at
most 256 identities. The sets start disjoint. The model assumes a trusted
edit and validated inputs. The evidence mask already incorporates the
actor, revision, update set and current authorization checks. A new edit
starts another window.

Seven counterexample queries cover exclusive membership, replay, atomic
batch rejection, grant provenance, incomplete scans, retirement and the
order of two complete scans on one base. Four satisfiable controls exercise
acceptance, partial ineligibility, a paused scan and partial retirement.
These are properties of the set transitions. The model does not prove Rust
refinement, identity encoding, authorization, file locking or crash recovery.
The dashboard integration tests separately exercise a reopened store.

### Directional retries of a local Git move

The [recovery model](recovery_move.smt2) checks a single direct ref pair
against the conditions sent to Git by `move_candidate`. Exactly one ref
owns the approved commit before and after each successful move. Arbitrarily
many same-direction attempts can succeed at most once until another
writer changes that pair. An exact inverse restores eligibility. The
protocol does not identify a delayed request from an earlier cycle.

The model assumes serialized transactions on this pair and compares
only pre- and post-states. It gives no guarantee about crashes, symbolic
refs, visibility during a write or concurrent worktree administration.
The [public replay](../scripts/public_branches.py) checks the final ref
state after competing CLI requests in both directions.

### Selector recovery across an interrupted activation

[The activation model](activation_retry.smt2) follows two serialized
calls to [the switch](../scripts/activate.py) and an optional intervening
writer with a distinct binary. Zero denotes an empty installation.
An attempt must observe its expected selector and pass a fresh review.
The model distinguishes interruption before replacement, loss of the
final directory sync, loss of the acknowledgement after sync, and success.
For a replacement without a confirmed sync, either the old or new pointer
may be recovered. A retry observes the resulting selection independently.

Eight counterexample queries check refusal, receipt durability, lost
acknowledgement, stale expectations, competing writers, renewed review,
convergence and idempotence. Seven satisfiable queries exercise both
outcomes of the interrupted sync, lost acknowledgement, contention,
review refusal, initial installation and a same-binary request. Run
`bash verification/models.sh` to check the expected answer sequence.

The model assumes atomic replacement and that a successful directory
sync makes the pointer durable. It assumes both retained executables
are valid. An implementation must still validate those files, the
approvals and the checkout. The model cannot detect an intervening
change away from and back to the same digest, or establish how a real
filesystem handles a crash. The [Linux tests](../scripts/test_rehearse_activation.py)
exercise the switch separately with injected failures.

### Restore a local preview pair without guessing a backup

The [preview recovery model](preview_recovery.smt2) describes visible
states of `recover_previous` in the [packager](../scripts/package.py).
Positive identities abstract verified archive digests; zero denotes an
absent object. The validity flags summarize the production file-type,
ownership, size, path and directory checks. A rename requires the
supplied prior digest to match both the existing manifest and the saved
archive. An already restored pair does not consume another saved copy.

Ten counterexample queries check denied writes, digest identity, sync
before acknowledgement, idempotence, interruption before and after rename,
loss of a synced acknowledgement, protection of a different complete
pair written between attempts, and rejection of a mismatched manifest or
saved archive. Ten satisfiable controls exercise each distinct relevant
state, including an absent canonical archive, missing staging on a
confirmed retry and an invalid existing staging directory.

Local Z3 5.5.0 returned ten unsatisfiable answers and ten satisfiable
controls. The [CLI tests](../scripts/test_package.py) independently
exercise a real local process exit between the packager's replacements,
an explicit digest-bound restore, denial, lost sync and retry. The
model assumes serialized callers and coherent visible state after a
process exit. It does not prove the Python implementation, SHA-256
collision resistance, filesystem power-loss behavior, or an artifact's
signature. No production deployment is involved.

### Two sequential permit requests over the full unsigned range

[The paired model](permit_pair.smt2) follows the arithmetic of
`check_restoration` in [the Rust harness](kani.rs). A zero first request
ends the sequence. A rejected first request creates no permit. An accepted
first request dispatches before the optional second request. A blocked
second request is cancelled. With two live permits either drop order is
allowed.

Each charge and capacity is bounded to the unsigned 64-bit range.
Subtraction and refund use arithmetic modulo 2^64. Separate unbounded
integer sums specify feasibility and conservation. Six queries check
admission, queue status, live balance, cancellation, the intermediate
refund and the final refund. Six controls include a pair that wrapping
addition would admit incorrectly and a repeated refund that would lose
the correct balance.

Run `bash verification/models.sh` for the model and
`bash verification/retry_replay.sh` for the concrete boundary cases
against the actual Rust implementation. The arithmetic model abstracts
the queue, permit identities and atomics. It does not discharge the
combined Kani proof for Rust or cover overlapping dispatchers.

### Two refunds during arbitrary subset cancellation

The [scheduler replay](queue_history.rs) enumerates all 64 survivor sets
of a six-job queue, all 36 pairs of callback positions for two worker
refunds and capacities 15 and u64::MAX. The 4,608 histories use actual
permits. When both releases occur at the same callback, both workers
receive their permit before the owner waits for either acknowledgment.
The replay checks the balance after each callback, stable survivor order,
head blocking and full restoration on drain. The callback positions are
exhaustive for this fixture. The OS chooses the worker interleaving.
Run `bash verification/retry_replay.sh` to exercise the production code.

### Shared record coverage and exact leaf associations

[The pnpm cohort model](cohort_coverage.smt2) follows the exact
`(package, old version)` key and importer-user coverage in
`lockfile/pnpm/workspace.rs`. For an arbitrary user witness, the
inductive invariant partitions the approved users into remaining
and consumed approvals and requires a changed user to belong to the
affected roster. A successful final traversal with no unused approvals
therefore changes all and only the users of affected records. An
unaffected installed version is independent. The separate optionalness
fold records whether any user of the exact post-update record is
non-optional. It also checks that two target receipts cannot disagree on
the target version or integrity, and an existing target digest cannot
be changed by an accepted proposal.

[The NuGet model](leaf_binding.smt2) follows the two exact-spelling maps
in the offline verifier `lockfile/nuget.rs`. Each successful update
consumes one matching receipt and archive and reserves its normalized
package ID. The conservation and uniqueness invariants exclude
duplicate normalized updates and leftover entries when the final maps
are empty. The model checks that mismatched version, hash or required
conditions do not authorize a record change, that a successful update
binds the new version/hash to the receipt, that unrelated normalized IDs
are unchanged and that equal initial manifest/lock cardinalities with
unique exact lookups leave no extra entries.

Local Z3 5.5.0 returned fourteen unsatisfiable counterexample queries
and ten satisfiable controls for the cohort model, and twelve
unsatisfiable queries and eight satisfiable controls for the leaf model.

The [hosted Reference run 77](https://github.com/mkusaka/renovo/actions/runs/52970495478)
at `b5a8606639f71fc2a9128f0027e60c13f8df3eb93e3d8fd7571db0b1c3d90fd4`
failed at the cohort model before the Kani and Verus steps. The native
runner installed Ubuntu Noble Z3 4.8.12-3.1build1, which rejects Boolean
constant arrays under the explicit QF_AUFLIA logic selection. This was
reproduced in a private local extraction of that exact Ubuntu package
(SHA-256
`3b15884d5f77563b2941f5c679ce9c3d252d098340094f46b891bc57603e3793`,
independently checked against its published package index). In particular,
the unmodified cohort model returned an unknown constant `const`
diagnostic and exit 1.

Both array models now select `ALL` to permit their unchanged
quantifier-free formulas with constant Boolean arrays; no assertion,
counterexample query or satisfiable control was removed. The independent
Z3 4.8.12 and Z3 5.5.0 runs returned the same expected results for all
registered models, including all 106 unsatisfiable and 83 satisfiable
queries in the fourteen-model provider/graph verification branch. The
model runner also reports a failing solver's exit status and captured
diagnostics rather than silently stopping on a nonzero exit. A synthetic
exit-7 solver confirmed the diagnostic and hard failure were retained.
This local dual-version result fixes the reproduced parser incompatibility
but does not mark the hosted Reference run successful; rerun on the
corrected integrated revision.
These are abstract inductive obligations for the candidate contracts,
not a verification of BTreeMap, parsing, serialization or cryptographic
hash implementations. Rejected proposals may discard temporary in-memory
changes; the properties concern accepted outputs. The production
implementation and its executable regression tests must be verified
separately. Neither model authorizes a registry request, publication,
lockfile modification or a broader version grammar.

The corresponding implementation checks are recorded separately in
[the pnpm guide](../docs/pnpm.md) and [the NuGet guide](../docs/nuget.md).
The pnpm candidate `66e1105d` passed 28 Nextest cases and independent
pnpm regeneration checks. The NuGet candidate `e88cb7d3` passed 11
Nextest cases and independent SDK lock generation. These are separate
runtime observations of the candidate implementations, not additional
properties proved by these abstract solver models.

### Development replay check on the integrated candidate sources

With stable upstream Rust and mold on 2026-12-31, the standalone
replay script passed 18 composed scheduler tests, one full-width pair
test, one full-width single-request test and two supervisor tests. The
targeted budget mutation suites detected all 33 variants across
admission, refund interleaving, supervisor reservations and FIFO.
The output/input/encoded writer suites detected all 34 variants.
These checks exercise the production source fragments and finite
mutations; they do not replace the symbolic Kani results or native
worker-isolation verification.

### All-member merge intent without permission aggregation

The [dependency-free production fold](../src/reconcile/lifecycle/merge_intent/condition.rs)
combines a member's automerge preference, its PR mode and its platform
mode with an independent trusted-policy flag. Empty groups have no
intent. Any opt-out prevents a positive intent; a non-PR member or a
mixed platform mode has the same effect. A unanimous supported
group is still disabled when the trusted flag is false. This result
is an annotation, not authorization to merge or a substitute for
identity validation in the surrounding reconciliation code.

[The inductive model](merge_intent.smt2) verifies that an arbitrary
prefix's opt-out or unsupported mode cannot be masked by later
members, that any positive result satisfies every arbitrary earlier
member and the new member, and that two summaries cannot create a
permission by combining mismatched modes or differing policy intent.
Z3 5.5.0 returned ten unsatisfiable counterexample queries and eight
satisfiable controls. The model does not prove the surrounding Rust
identity parsing, group membership, SCM conditions or any write.

The [standalone harness](merge_intent.rs) imports the production fold
directly and compares its result with independent existential checks
over the member list. It also checks reversal and the independent
trusted-policy restriction. Local stable Rust passed all 40,960
combinations of four members' three flags, every prefix length and
both trusted-policy values against the condition source at
`ae2aa884ac3ff9a6d15705893042629cbfaaf3d848bd97c5ec521ae67a87f9c8`.
The official Kani 0.69.0 / CBMC 6.11.0 run verified the same
production-importing harness with unwind 5: zero of 299 checks failed,
two unreachable, one verified harness and 8.494997 seconds of verification
time. The condition source SHA-256 was
`25d3e3450aeb99f687cad4fbc30210f35e862b6569429745a73f0209ba108c77`
and the harness SHA-256
`6c2fb416e6cc408c532bdbf7d9dbf7573dd9fbe27462446d10bc791daf73750f`.
The symbolic target covers four arbitrary members and all prefix lengths,
not arbitrary-length iterator behavior; the separate induction model
addresses the abstract recurrence.

```sh
bash verification/kani.sh merge_intent_members
```

### Repository policy restriction on full-width quotas

The [production policy condition](../src/reconcile/lifecycle/repository_policy/condition.rs)
intersects two independently reviewed quota limits. Zero denotes unlimited;
a positive limit cannot be lifted by another profile. The resulting
remaining capacity must be the lesser of the independent balances after
saturating subtraction. For the dashboard, both profiles must permit
display, either can require approval, and an approval requirement without
the required display is rejected.

The [production-importing harness](repository_policy.rs) checks identity,
commutativity, associativity, the exact combined remaining capacity and
both upper bounds, using four arbitrary full-width `usize` quantities. It
also checks all five independent Boolean dashboard inputs. It does not
authenticate the profiles, establish their repository identities or
authorize a state change; those are separate integration conditions.

On the exact condition source of
`009fe84d16b00a50970cb38b2499d6234ee87313bd8daa399877735c1ea38263`
(SHA-256
`d9252b9d22bceb9c5ca353f4373bb0b05c0f8abcae7b65c6826043744bb7d699`),
the independent stable-Rust replay passed three tests, including 1,296
quota inputs and 32 Boolean combinations. Official Kani 0.69.0 /
CBMC 6.11.0 verified the imported condition with unwind 2: zero of 38
checks failed, one successfully verified harness and 11.969133 seconds of
verification time. The harness SHA-256 was
`aac135bbcc85bc30a447f67fcb1da1e426c31989d44e80e2d833354528b739a8`.
Unlike the separate Verus natural-number model, this check imports the
production functions directly and covers their full machine-word inputs
at the verified x86-64 target.

```sh
bash verification/kani.sh lifecycle_policy_restriction
```

### Verus executable specifications and arbitrary-prefix logic

[The independent Verus specifications](verus_logic.rs) use safe executable
arithmetic and Boolean transition functions with checked contracts. The
budget specification maintains `free + held = capacity` and
`pending <= free` through initialization, a possibly stale-but-safe
observation, a genuine permit refund and a single accepted debit.
The verifier checks that the modeled unsigned arithmetic cannot overflow
or underflow under these stated preconditions.

The intent specification checks the initialization and append transition,
preservation of an arbitrary earlier member's restriction, the absorbing
nature of an opt-out and unsupported mode, and the independent trusted
gate. The natural-number quota specification proves the identity,
commutativity and associativity of the zero-as-unlimited intersection and
that the combined remaining capacity equals the smaller of the two
individual remaining capacities.

These are independent executable specifications and mathematical
transition proofs. They do not prove that every production operation
implements those contracts, establish real thread or filesystem
behavior, authenticate a policy, or authorize a merge. The Kani
production-importing harnesses and concrete integration tests supply
separate implementation evidence.

Run the official pinned release on Linux x86-64:

```sh
bash verification/verus.sh
```

The script verifies the official archive SHA-256, requires exactly the
matching Rust 1.100.1 compiler, and uses a temporary directory and one
verification thread. A local caller may provide `RENOVO_VERUS_ARCHIVE`
as an absolute path to the already downloaded archive; the same digest
check still applies. The script does not switch the host's default
toolchain and rejects a result with any fewer than the 14 expected
verified functions.

The local run of
[Verus 0.2026.12.27.fb52791](https://github.com/verus-lang/verus/releases/tag/release/0.2026.12.27.fb52791)
with Rust 1.100.1 verified all 14 functions and reported zero errors.
One verification thread took 3.402 seconds in total (238 ms SMT time).
The official archive SHA-256 was
`5ba9497f2f90cf652b3aced4b5cb259cac6345b69f47c4c704c6a8702e78ac75` and
the specification SHA-256 was
`972425dd9c550bed990033edc6dc8e2652411a450826cd67020871860f0d7ca3`.
The Reference workflow and its release-gate step register now explicitly
include this separate Verus result. A second invocation through the pinned runner,
reusing the locally verified archive and compiler, again returned 14
verified functions and zero errors in 2.716 seconds.
