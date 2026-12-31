# Budget proof target

**Verified individual accounting transitions, fixed-size permit cases, two specific refund interleavings and the full-width sequential two-permit case with a preallocated queue.** The general default-allocation multi-permit symbolic proof and unrestricted concurrent-dispatch histories remain open. The standalone harnesses use production code and stay outside the normal Cargo test targets. Unit test success does not imply proof success.

See the [SEC-01 through SEC-10 evidence map](boundaries.md) for the distinct production, model, runtime and open deployment boundaries.

For a manual Linux x86-64 CI run, start with Rustup, curl, GNU coreutils
and tar on an ephemeral runner. The script verifies the pinned archive
digest, installs its matching Rust toolchain in a private directory,
copies the selected production and harness sources and prints their
fingerprints. Pass one or more harness names to share a single toolchain
installation. Without arguments the script runs `single_permit_restoration`.
The Reference workflow selects 23 standard harnesses and a separate preallocated two-job proof. They run sequentially with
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

The runner supports optional local reuse of a previously obtained
trusted archive (`RENOVO_KANI_ARCHIVE`) and trusted exact official
compiler root (`RENOVO_KANI_TOOLCHAIN`). Both paths must be absolute.
It copies and verifies the archive against the same pinned release
SHA-256, and requires the exact
`rustc 1.102.0-beta.1 (0330530c0 2026-12-21)` compiler identity in
both the fresh and cached paths. The default workflow still uses
a newly installed private compiler and private Cargo/Rustup homes;
the optional cache does not switch the caller's default toolchain.
This trusts the caller's expressly approved compiler cache rather
than authenticating an arbitrary installed executable by its display
version. A corrupt archive was independently refused before
extraction and a compatible archive with a wrong stable compiler
was refused before starting a proof.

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

The follow-up [Reference run 78](https://github.com/mkusaka/renovo/actions/runs/52974372084)
at corrected main
`1e3f63cdaddf1ec9345cff2bb4d536827276363194f2a8a88221359c9d135bf7`
then completed the verification and coverage jobs successfully. The
[verify job](https://github.com/mkusaka/renovo/actions/runs/52974372084/job/164017855212)
passed the registered thirteen models on its installed Ubuntu solver,
all 18 standard Kani harnesses, the separate preallocated two-job
harness, and official Verus with 14 verified functions and zero
errors. An independent exact archive of the same main verification
tree also passed all 96 unsatisfiable queries and 76 satisfiable
controls on both Z3 4.8.12 and 5.5.0.

The separately fixed
[coverage job](https://github.com/mkusaka/renovo/actions/runs/52974372084/job/164017855218)
completed its unmodified test assertions and reported:

| Aggregate coverage | Covered / total | Actual | Required |
| --- | ---: | ---: | ---: |
| Lines | 48,346 / 52,081 | 92.83% | 85% |
| Functions | 4,477 / 4,748 | 94.29% | 85% |
| Regions | 60,761 / 67,489 | 90.03% | 80% |

This establishes that both red jobs of the earlier run succeeded on
the corrected source. It is not a final-tree proof, an expansion of
the verified harness bounds or evidence for the remaining run jobs
before their own completion.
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

### Loom bounded parallel dispatcher and worker refunds

The [standalone Loom runner](loom.sh) uses a separate locked workspace
([manifest](loom/Cargo.toml), [lockfile](loom/Cargo.lock)) and no additions to
the normal Rust dependency graph or main lockfile. It imports
[production scheduler source](../src/budget.rs) and uses Loom's Arc and
AtomicU64 in place of the corresponding standard-library imports. The
inverse of exactly these two substitutions must recover every production
byte. No queue logic, arithmetic, orderings, release behavior or condition
is substituted.

The [harness](loom/src/main.rs) has one owner of the FIFO and two worker
threads independently dropping real imported permit objects. It explores
a dispatch attempt, tail cancellation and both worker refunds, including
the case where a refund occurs between the observed budget and debit.
After joining both workers, the oldest surviving request must be the one
admitted or retried, the exact charged balance must hold, and the final
permit drop must restore all capacity. The maximum-word case admits the
oldest request only after both full-width reservations have been released.

Run on a Rust host with Python 3.11+, Cargo and shell utilities:

```sh
bash verification/loom.sh
```

Loom 0.7.3 is pinned by the verification-only Cargo lockfile and the
registry archive SHA-256
`f1611ddbf89dc6ae42cfbd51fc207836140130257646eab8d6d2fb16577db2d2`.
All external lock entries must be checksum-pinned crates.io packages.
The runner fetches locked dependencies, builds offline in disposable
storage, clears environment model checkpoint/limit overrides and
fails rather than reporting partial verification on timeout. The
model uses a three-thread maximum and a 1,000-branch safety bound;
it sets no permutation, preemption or model-duration cutoff.

The local official-stable Linux x86-64 run, with a two-job build and
5 GiB virtual-address ceiling, compiled successfully and completed
all three modeled scenarios:

| Scenario | Explored histories | Admitted before joins | Blocked before joins |
| --- | ---: | ---: | ---: |
| Oldest job fits after either refund | 2,300 | 497 | 1,803 |
| Oldest job requires both full-width refunds | 2,263 | 72 | 2,191 |
| Oldest job already fits | 3,902 | 3,902 | 0 |
| Total | 8,465 | 4,471 | 3,994 |

The production source SHA-256 was
`4f60a5f2b80e88a3253536b987cb3f163ba9355f2ebae069a84247ea0aa8bd4e`;
the transformed source SHA-256 was
`dbb961f03c96619ca0aa047546961be4ee152bf748e32f4514a3823789c3abe6`,
the harness SHA-256
`ce027646849f61fca45359d6b18c17b821dc8234d86aaade90908369a4d128f1`
and the verification lockfile SHA-256
`0e1c28103b7e030c4d13ec5f4d9a98b9913b09358f19f85dcbd04cea08d4327a`.
The build completed in 14.23 seconds. These are finite real Loom
histories of instrumented production-derived code, distinct from
symbolic arbitrary-width Kani arithmetic and the independent Verus
transition specification; no unrestricted concurrent queue, arbitrary
thread count, real OS scheduling or sandbox runtime is proved.

### Graph-preserving NuGet dependency topology

The [graph verifier](../src/lockfile/nuget/graph.rs) accepts only the
canonical complete direct/transitive graph. The production validation
requires all declared direct roots, each existing target and range
constraint, reachability from those roots, and complete topological
removal. An approved direct update must bind its archive/receipt and
preserve the record's exact dependency map; the graph and constraints
are revalidated after the version and hash changes.

The independent [graph induction model](graph_topology.smt2) checks
the residual incoming count for each edge removal (using the 4,096-edge
bound), that removing a ready vertex preserves the no-incoming-edge
property of the removed set, and that the mathematical removal rank
strictly increases on every edge between removed vertices. Induction on
a positive-length path then precludes a closing edge when all vertices
are removed. Separate reachability closure and exact row-replacement
checks preserve reachable witnesses and all target/range identities
when the approved row equals the original. Seven satisfiable controls
include concrete residual-count changes, an accepted edge, a possible
remaining-to-removed edge without the ready condition, a new reachable
child, and the ability to change an edge if receipt-row equality is
omitted.

Local Z3 5.5.0 returned ten unsatisfiable counterexample queries and
seven satisfiable controls. The complete registered suite now passed
106 unsatisfiable queries and 83 satisfiable controls across fourteen
models. The model uses natural-number counts, validated Boolean edge
membership, abstract range identities and mathematical rank witnesses.
It does not prove Rust map parsing, actual Kahn worklist execution,
archive hashes, version range semantics, production grant authority or
native restoration.

Separate production evidence is recorded against graph source SHA-256
`1f64a93a39810fd16b8b40b22a20234bb70051861513ba5c0e622103a0567f2a`
at
`6e0703932acdd5e41406ab239acd63f7201caad888a105698707d90438a3d864`:
the provider lane reported 17 focused tests and two library tests passing,
including missing/dangling records, cycles, orphaned graph components,
changed dependency receipt maps, invalid incoming constraints and the
1,024-node/4,096-edge limits and overflow cases. Independent .NET SDK
10.0.405 tests exercised the locked native path, exact and frozen
restoration, and held changed-topology or stale input. These results are
not asserted by the graph induction model; see the provider's direct
verification and compatibility records for the exact tested scope.

### Bounded Miri execution of production Rust contracts

`verification/miri.sh` copies the three production modules without modifying
their source and compiles an independent no-dependency crate for Miri. It pins
the official nightly-2026-12-31 toolchain (Rust 1.103.0-nightly,
528ecff3e 2026-12-30) and matching Miri 0.1.0. The three tests exercise
concurrent actual permit drops and dispatch, permits surviving scheduler
destruction, and reviewed merge/quota restrictions with full-width boundary
values. Three explicit interpreter seeds (0, 1 and 2) passed all nine selected
executions on Linux x86_64. The toolchain setup and isolated test runs succeeded
without loosening Miri isolation. The exact source SHA-256 values were:

| Source | SHA-256 |
| --- | --- |
| budget.rs | `4f60a5f2b80e88a3253536b987cb3f163ba9355f2ebae069a84247ea0aa8bd4e` |
| merge condition | `25d3e3450aeb99f687cad4fbc30210f35e862b6569429745a73f0209ba108c77` |
| repository policy condition | `d9252b9d22bceb9c5ca353f4373bb0b05c0f8abcae7b65c6826043744bb7d699` |
| Miri harness | `0866b5f586c4d6bfa10558c1036bde6a254701b266fe20536f1f347419813b13` |

This is bounded executed UB/data-race detection, not an exhaustive proof of all
scheduling histories, system calls, parser behavior, worker isolation, external
credential policy, or production operation. The separate Kani, Loom, Verus,
SMT and integration gates remain necessary. The reference workflow now requires
the Miri gate and independent NuGet leaf/graph SDK comparisons; their success
cannot be inferred from another job's green status.

### Go companion ownership and checksum history retention

The [Go companion guard](../src/providers/go_companion.rs) distinguishes
exact sibling go.sum ownership from workspace/vendor descendants using
delimited directory prefixes. Its [Git path](../src/git/go_companion.rs)
also checks a committed toolchain exception by matching every original
byte before and after the parsed version span. The reviewed
[direct-leaf checksum verifier](../src/lockfile/go_sums/leaf.rs) retains
canonical prior rows rather than pruning checksum history. A checksum
key separates ZIP and /go.mod kinds at a shared module/precedence
identity; a different raw version spelling or a mismatching existing
digest is refused.

The independent [Go history model](go_history.smt2) checks:

- a trailing directory separator excludes a longer sibling stem,
  while exact sibling and descendant paths behave distinctly;
- the accepted toolchain span replacement preserves its prefix and
  suffix regardless of a different token length;
- every accepted checksum insertion/reuse preserves all previously
  present rows, does not alter the opposite checksum kind, keeps the
  common raw version identity consistent for every retained row, and
  preserves the 4,096-row bound;
- the exact current-root then target-receipt cardinality/phase invariant,
  which cannot complete with leftover receipts under the assumed
  successful distinct exact-key consumption.

These are abstract symbolic strings, arrays and integer invariants.
The model assumes valid parsed directory components, supported span
boundaries, normalized precedence identities, independently validated
digests and successful exact receipt lookup/removal. It does not prove
Rust parsing, the BTreeSet lexicographic range optimization, the
`go.sum` serialization, archive metadata or cryptographic hash
verification. It does not confer publication or registry authority.
The general symbolic lexicographic-range query was not established
within a ten-second local attempt on either tested solver and is not
included in the verified obligations.

The complete fifteen-model suite returned 123 unsatisfiable
counterexample queries and 93 satisfiable controls on both Ubuntu
Noble Z3 4.8.12 and Z3 5.5.0, including 17 proofs and ten controls from
the Go model.

Independent production evidence is at the provider lane's fixed
guard revision
`ea68bdad8b3efb80b4e24389c8de27fc50e5d29e7c2ac6e72c96536299d98068`
(provider guard SHA-256
`19a27b12ce4085900e58c928237d94d95b4d44e1277fe84d0673317418985b30`,
Git guard SHA-256
`3ddbf2e47e385f8ca5d006436d15ee3613f9d82d0c7b63cb8af4932a1946a7c4`)
and leaf revision
`19e406fd217d640d77e64f75433a1e4205ecac6fd6b5b34d538cf0281b9ec574`
(leaf source SHA-256
`eb118810291c99006556072c409d2b32b4d0955ae109dbf2481e3ff9f4bad432`).
The independent lane reported 20 targeted and two production unit
tests passing, successful Clippy, and real Go SDK 1.27.5 fixture
checks with four exact native results, four repeated fresh results,
four ordinary-path holds and four stale-input holds. Those are
separate executable verification results, not results of the SMT model.

### Loom concurrent shared supervisor and output CAS loops

The same independent locked Loom 0.7.3 workspace now also builds the
[pressure harness](loom/src/pressure.rs). It uses the real production
shared supervisor budget, reserve operation and permit destructor
extracted from [dispatch.rs](../src/dispatch.rs), as in the independent
production replay. Only the import of the instrumented atomic types
and the constructor's `const` qualifier change in the extracted
fragment: Loom's atomic initialization is a modeled runtime operation.
The inverse transformation must recover every extracted production byte.
The [shared output claim](../src/sandbox/supervisor/unix/output.rs)
is imported whole with only the atomic import changed and independently
inverse-compared. Loom 0.7.3 supports the production `try_update`
operations, so no compare-and-swap loop, error path, ordering or
arithmetic is replaced by a mock.

The supervisor harness has two workers obtain real imported permits
or a refusal. Both workers wait for a separate release signal until
the observer has received both results, so the exact cumulative live
reservation is checked while actual accepted permits remain held.
An oversized or contending reservation cannot exceed capacity; either
worker can win the contention case. Both drops must then restore the
entire capacity. The output harness calls the actual cumulative claim
from two workers independently, checks exact consumed bytes after
joining, and verifies the expected outcome sets. Positive controls
require both possible winners in the contention cases, successful
full-width accounting and rejection of an oversized claim; zero bytes
are also exercised in the output path.

The official-stable locked offline build passed in 18.17 seconds on
Linux x86-64, and the original 8,465 scheduler histories passed again.
The same model limits apply (three threads, 1,000-branch safety bound,
no explicit permutation/preemption/duration model cutoff; hard
process deadlines). Additional pressure results:

| Scenario | Explored histories | Independently observed admission outcomes |
| --- | ---: | --- |
| Supervisor contended | 54 | Either worker wins, never both held |
| Supervisor full-width | 162 | Both hold exact total capacity |
| Supervisor oversized | 9 | Only the other worker admitted |
| Shared output contended | 54 | Either claim succeeds, not both |
| Shared output full-width | 54 | Both claims succeed |
| Shared output zero/oversized | 45 | Zero accepted, oversized refused |
| Additional total | 378 | Every expected outcome observed |

The two harnesses together completed 8,843 finite histories.
The full source hashes remained unchanged at current main
`1e3f63cdaddf1ec9345cff2bb4d536827276363194f2a8a88221359c9d135bf7`
and the observed next integration candidate
`9ec6a90cb56accd069568eab29957e208f3f0406b4b7b6fd1824a1b8270f6965`:

| Input | SHA-256 |
| --- | --- |
| Production dispatch source | `7ad37208b0c136d0be13b1856504b00c7b94426217eab49c867e9beecbfadf81` |
| Extracted production supervisor fragment | `54b9ee4e9829faa1eed445351806571c15c1ca14de08befc2d9f8caa05c6eeb1` |
| Instrumented supervisor fragment | `e75896a7a9489a3e87ef2800d282f0f917b52c645f93f59d819951768263d529` |
| Production output claim | `098a44627adee2c1a5aa0dc54b7eeb100696205eaba9f65d2425ffaae00a751c` |
| Instrumented output claim | `6e1db487a9799ddc4f41ccd0e1ec4d01f963c2f0176b2a432967a730dc1e600e` |
| Pressure harness | `2dba6ea1dff8ffa53e9eacc2a099c06926d86a3fa4f2c1ed1ca14ac5870fab33` |

Both lockfiles remained unchanged. The production fragments are
independently checked for the listed bounded amounts, actual modeled
concurrency and observed outcomes; this is not a general proof of
arbitrary allocator/thread histories, process cancellation, Linux
scheduler behavior, physical worker memory or network isolation.

### Exact abandonment elapsed-time condition

The [production abandonment arithmetic](../src/planner/operations/abandonment/condition.rs)
uses a strictly elapsed duration on two independently supplied
timestamps. When the threshold or timestamp is absent it reports
no abandonment observation; a future latest timestamp is separately
flagged and cannot be abandoned. The subtraction checks the future
boundary without wrapping.

The [direct harness](abandonment_condition.rs) imports the production
condition unchanged and compares it to independently widened
`u128` addition, treating both optional values and both observation
times as arbitrary full-width inputs. It proves exact strict
threshold behavior, the presence condition, the future flag,
and monotonic behavior for a later observation (an existing true
abandonment cannot revert, and a once non-future timestamp cannot
become future). No source selection, registry timestamp trust or
planner operation authorization is inferred.

On the exact condition source at
`500fb78aee9afb542721d07e1cda2c1647df1a2f8101bef0a340ab1b1fa0765f`
following the tested C9 source, SHA-256
`e9440dcdacc587242ff8b0c708f276fbb83044c33c8cd5d1c95b82d646257006`,
the independent Rust replay passed two tests (1,764 optional-value/
time combinations in the standalone replay, plus the production
boundary test). Official Kani 0.69.0 / CBMC 6.11.0 verified the same
imported source at unwind 2: zero of 85 checks failed, one successfully
verified harness, 0.82728523 seconds of verification time. The harness
SHA-256 was
`230becb48d524d7b8894ef1e42cbec4a0d99609b31305b1832ac45e0edcf9254`.

```sh
bash verification/kani.sh abandonment_measurement
```

The actual independent proof also exercised the optional archive and
compiler cache path using the official checksum-verified Kani release
and its matching Rust beta installed in a separate Rustup home. The
caller's default stable compiler was unchanged. Both wrong archive
digest and wrong compiler cache controls were rejected before solving.
The provider lane separately reported Ohm targeted 548 passes (13
skipped), Clippy success and 580 checked abandonment-policy observations
with no differences for the fixed tested source. The direct Kani
condition proof does not validate the policy resolver, manager-specific
timestamps or those external observations by itself.

### Independent npm lock-only and Terraform platform/receipt models

The [npm lock-only verifier](../src/lockfile/npm.rs) presently checks
reviewed old/next records, valid unchanged root range, strict installed
version increase, distinct integrity, exact preservation of every
other node field, equal before/after graph, and parsed native lock
equality. The [native editor](../src/lockfile/native.rs) changes only the
selected node's three borrowed JSON string literals (version, resolved,
integrity). Its sorted checked-slice loop keeps the original bytes
between replacements. The manifest and the lock root declarations are
not changed by this operation.

The [independent npm model](npm_lock_only.smt2) checks 15 obligations:

- Initial receipt ownership and inductive exact-key consumption. A
  successfully consumed receipt cannot be reused or swapped across
  different names. Equal input lengths, map size at most the raw
  receipt count and successful distinct removals jointly exclude
  collapsed duplicate or unused raw receipts at completion.
- Exact reviewed record replacement, preservation at any unselected
  key, strict precedence/non-replay, unchanged non-editable fields,
  unchanged root declarations and all graph edges at acceptance.
- Original cursor progress, unchanged-gap position correspondence,
  rejection of an overlapping next span and unchanged suffix
  position correspondence after a variable-length replacement.

Seven satisfiable controls include collapsed receipt cardinality,
a real accepted increase, rejection of a changed edge, different
unselected record, and both growing and shrinking replacement
lengths. The model takes parsed node identities, root range
admissibility, exact old/new receipt contents, archive acceptance,
validated span boundaries and graph checks as premises. It does not
verify Rust's parser, borrowed pointer/literal acquisition, semver
implementation, crypto, execution or whole-system I/O. Separate
checked Rust/npm fixtures, not these formulas, established two native
updates, one unchanged record, frozen/read-only, stale and replan
results for the current bounded case.

The [Terraform verifier](../src/lockfile/terraform.rs) verifies a
complete caller-authenticated provider and platform roster, consumes
one checked receipt by exact provider/version/platform key for every
old and selected next release, and checks old canonical hashes before
replacing the reviewed provider's version/hash set. Distinct platform
receipts can legitimately contain identical extracted file inventory
and thus the same h1, so hash-set cardinality is not a platform
coverage count. ZIP SHA-256 and file-inventory h1 are independently
checked; proof of correspondence with the reviewed real archive is an
external supervisor responsibility.

The [independent Terraform model](terraform_platforms.smt2) checks 17
obligations: pointwise receipt partition through unique exact-pair
consumption, no cross-key writes, complete traversal/empty remainder
implying the original exact roster, monotonic visited/digest set
membership and correct deduplication, canonical old/new set equality,
strict version replacement, preservation of any unrelated provider
and the maximum 1,024 receipt bound for 64 providers and 8 platforms.
Six satisfiable controls include a genuine equal-h1/missing-platform
witness, a second receipt with the same digest, a changed provider and
minimum/maximum receipt counts. The omitted-platform witness
demonstrates why an equal hash set alone cannot establish coverage;
the actual assertion additionally requires traversal of the explicit
authenticated platform roster. The model assumes exact parsed
provider/version key identities, known platform vocabulary and digest
identity; it does not prove the Rust map, parser/base64/archive
checks, registry, supervisor or cryptography. Independent Terraform
1.17.3 inert filesystem-mirror testing covered seven before/after
lock and independent repeat cases (including same-content h1
deduplication), three exact native byte and repeat matches, and hold
cases for omitted platform and stale inputs; those are separate
executable results.

The model sources and checked feature source identities were:

| Input | SHA-256 |
|---|---|
| npm lock verifier, integration `953ba4da9faeeac9fb41f041607307783995afd798ed2ecd79ac2929d59a8581`, unchanged in `d7457d3e1184fd000fd55f6b70ff345c4a0d81f6f2bd953e50550a2ae7db9a7f` | `20b2f85831591dbf04909256011dae6a135fc0626aebb927dfdd9ddb7df917b5` |
| npm native editor, same revisions | `8264b78d1d8a5b8bd30af449148526f1f71c74390cb0245eb26f1f31581542d2` |
| npm lock-only model | `ec09f06e41fc0f000f62366d6f9f5dc24760228e3ec74d19c86d158aeaeca7e5` |
| Terraform lock verifier, feature `9afc8a5e928af9c37a0f3883f2b0374004e9bffa740ad6e407fedd16d36fb1c6`, unchanged in E verified `a87e57d517cfbd8fe9de560cae0a5894cfd3a52dcb8bc7577e1e0382903eca03` | `78703e3959f83ee42d210edc3decebbb4b07422d79c014cda23b1329274c5420` |
| Terraform platforms model | `339e74b3d614111abef15ed69bb18cb82f77c976b86529716ef977d03b8cda2b` |

Both the archived Ubuntu-compatible Z3 4.8.12 and separately pinned
Z3 5.5.0 completed the full 17-model runner: 155 unsatisfiable
independent obligations and 106 satisfiable controls, in the expected
per-file order. These add 32 modeled obligations and 13 controls,
not production-code proof coverage.

### Exact Gradle channel and reviewed timestamp conditions

The [pure production condition](../src/registry/gradle/condition.rs)
keeps channel eligibility, current deprecation context, observation
freshness, effective minimum age and individual release age independent.
The [direct harness](gradle_condition.rs) checks all arbitrary
Boolean/optional-Boolean flag combinations, all `u64` values for
freshness and age with widened `u128` reference arithmetic, the no-age
zero behavior, future/missing timestamp boundaries and monotonic
observations. Kani 0.69.0 / CBMC 6.11.0 verified the exact imported
production module without modifying it: 0 of 139 checks failed, one
harness verified, 2.4439073 seconds, unwind 2. Official Rust 1.101.0
independently passed all four standalone tests, including 8,034
concrete combinations in its separate reference-test loop.

The [pure production Gregorian conversion](../src/registry/gradle/calendar.rs)
checks calendar fields, real month length, epoch bounds and signed
offsets before returning a value. The [direct calendar
harness](gradle_calendar.rs) has two separate symbolic targets:

- `gradle_calendar_safety` calls production on arbitrary full-width
  fields and proves invalid basic bounds are rejected, a returned
  timestamp is within the maximum observed epoch and no reachable
  panic, overflow, out-of-bounds access or unwind violation occurs.
  The exact imported source succeeded on official Kani 0.69.0 /
  CBMC 6.11.0, unwind 13, 0 of 185 checks failed (one reported
  unreachable), 7.17433 seconds. The solver reported caller-location/
  foreign function unsupported constructs, but judged the relevant
  reachable checks successful.
- `gradle_calendar_conversion` compares that same implementation to
  independently widened Gregorian cumulative month/year arithmetic.
  The initial full-width symbolic attempt reached this harness after
  the successful safety run, then the shared 50-second wall-clock
  deadline expired (exit 124). This semantic equivalence is **not
  symbolically proven**. The unchanged independent Rust harness
  nevertheless completed all 69,120 concrete date/time/offset
  combinations, including invalid fields, leap boundaries, years 1970
  and 9999 and offset extremes. The semantic target remains runnable
  separately; it is not counted in the successful CI harnesses.

The exact C feature source prefix was tested at
`bcf480d4f85d5c42a333e9e7273779456c9c2db14905d89fa5bdacfa246fcc7f`
and remained byte-identical at final
`6b5014d0e814d01947aaaaecf71419bdf1dc9d61fa09c42307c30b508a749fcc`.
Hashes:

| Input | SHA-256 |
|---|---|
| Gradle condition production | `c95a50bd0a7af624b7a6a6f7519a798950fc87dbddb66a0d1ed5d9dc2fe67a5f` |
| Gradle condition harness | `46ec50f48660887e504ea88061d4d73f3172d89512ff4ec315b7da8092293721` |
| Gradle calendar production | `453de170036fb76de53e175fa34e0bbad1da8a572e37275d27d97407d4a09017` |
| Gradle calendar harness | `eaa484fb39fe2877ab9e0a5e1a0facd46aa780646b08139799aa8085d40e19c2` |

The standalone Kani driver uses the older default Rust edition prelude;
the condition harness explicitly imports its reference-only conversion
trait. The calendar target passes scoped `RUSTFLAGS=--edition=2024`
matching the production crate, rather than injecting imports or editing
production bytes. This was necessary for exact source compilation.
The independent provider lane separately passed Ohm targeted 573 tests,
Clippy and actual typed/flag source observations (52/11 decisions,
zero differences, nine intentional holds), not proof of external
registry freshness, transport, parsing, or runtime authorization.

```sh
bash verification/kani.sh gradle_projection_conditions gradle_calendar_safety
bash verification/kani.sh gradle_calendar_conversion # currently unproven symbolic target
```

### Independent Pip canonical identity and ordered artifact roster

The separately opted-in [Pip hash-set
verifier](../src/lockfile/pip/hash_set.rs) requires exact canonical
requirements identity, matching old/new ordered artifact identities
(Python-ABI-platform wheel tag triple or separate sdist identity),
distinct new digests relative to **all** original and all previous
accepted next archives, exact selected version progression and no
change to any unrelated declaration/hash inventory. The
[requirements parser](../src/lockfile/pip.rs) canonicalizes ASCII
names by folding case and separator runs; aliases cannot be
independent declaration or receipt keys. Display spelling is retained
separately. A returned file map is a read-only proposal.

The [independent Pip roster model](pip_hash_roster.smt2) checks 25
obligations:

- The single-byte name fold emits only lowercase alphanumeric or a
  collapsed separator, does not grow the original byte count,
  preserves already-canonical input bytes and collapses different
  separator characters identically. Exact normalized-key insertion
  prevents admitting an alias a second time.
- Each accepted roster step uses the exact old source hash, the
  corresponding same identity, fresh next hash and a not-yet-seen
  identity. An inductive prefix of visited indices excludes skips,
  additions and omissions in an exact-length traversal of 1–32
  positions. Duplicate identities and reordering distinct identities
  cannot pass the same-position check.
- The global used digest set preserves every prior accepted/original
  digest; reassignment cannot reuse those values for a next archive.
  Each single insertion extends membership by exactly its independent
  identity/digest.
- A selected update removes its exact pending pin and receipt,
  changes only its own version/hash inventory, maintains root
  display/order/hash-count identity and advances to a strictly newer
  version. All arbitrary other pins remain unchanged.

Nine satisfiable controls cover real uppercase folding, first and
repeated separator behavior, alias identity, one and 32 member
successful roster steps, a reordered distinct pair rejected, reuse of
an existing digest rejected, and a selected update with another
untouched pin. This model does not prove PEP 503 Rust normalization,
parser/literal-span acquisition, full tag semantics, semver, wheel
format, archive cryptography, receipt provenance or execution; all
those parsed identity and trust boundaries are independent premises.
The exact production files were separately verified. Official Rust
targeted 11/11 and Clippy passed; pinned Renovate fixture compared four
declarations; native exact one, stale hold one and replan empty one;
Pip 26.3 metadata-only offline seven-wheel fixture checked six
old/new Linux/Windows/macOS universal-fallback downloads by archive
SHA, two malformed selected-hash denials, zero install/build/import
or external index requests. Python 3.12/3.13 each passed two static
tests, and the separate legacy fixture remained four declarations,
six verified payloads and two grouped updates.

| Input | SHA-256 |
|---|---|
| Pip requirements parser at E final `c7d70a3a2a3c0f80d2a3b805329c66fab9965f73b999cf34a8a374f4f52a3f9a` | `48aedee3e083486a85e63021a8e22834998d009046628708e6f9de9e81f837b8` |
| Pip hash-set production at same revision | `57586a02afec013e7abff94fe9e3e542e7ecf0dc7b1f3029810a47bde8e200a2` |
| Pip roster model | `182421d69f12d35e654c28f0b2db01d72a3dbf9e5141712e8c67a14b438cc5c3` |

The full 18-model runner completed on both Z3 4.8.12 and 5.5.0,
180 unsatisfiable model obligations and 115 satisfiable controls in
expected order. These are independent formulas, not an increase in
the number of proven production-code harnesses.

### Independent scoped authorization and observed lease lifetime

The [scope preflight](../src/isolation/scoped.rs) builds the exact
required datasource/package roster separately for each manager/workspace
partition. A matching grant additionally binds the repository,
workspace, manager, independently admitted job path, supported route
and exact package. Any missing, duplicate, additional or conflicting
binding fails the preflight before secret resolution. The
[local pinned source](../src/isolation/scoped/local.rs) consumes one
persistent marker before admission, takes the saved wall/monotonic
clock once, checks an at-most-60-second policy and builds the existing
lease's deadline. The [gateway](../src/isolation.rs) rechecks the same
deadline after trusted handle resolution; the read proxy consumes its
local lease before a matched forward attempt, including expiry or
transport failure. The transport separately checks its receipt time.
The [paired supervisor](../src/isolation/paired.rs) also discards
decoded output at its final observed cancellation/deadline check.

The [independent scoped grant model](scoped_grant.smt2) uses a
structural repository + manager/workspace + datasource/package key
and checks 24 obligations:

- Exact key consumption and partition invariants, including two jobs
  with the same package spelling but different datasource or
  manager/workspace. A successful step never touches another key.
  Equal per-job roster counts and successful distinct removals
  establish full selected coverage with no unconsumed required key.
- An abstract atomic marker is never re-created under the same pin;
  another pin is untouched. An admission consumes its one-time clock.
  The whole-group preflight gate makes partial partition success alone
  insufficient to resolve a handle.
- An actually issuable wall-relative deadline has positive remaining
  nanoseconds and strictly increasing issued/expiry time with at most
  60 seconds total. Fractional wall seconds do not round up an already
  expired authorization; time spent resolving the existing handle
  does not renew it.
- Wrong endpoint does not forward; an accepted exact forward attempt
  locally consumes the token even when expired or the transport fails.
  Revoked local tokens cannot forward. A received body at or after its
  transport lease deadline is not accepted. A cancelled or expired
  observed paired-supervisor completion cannot return results.

Ten satisfiable controls exercise real authorized scope, separate
partition of the same package spelling, different pin, partial-group
denial, timely transport, slow handle resolution, expiry at the forward
boundary, late response, final cancellation and successful observed
result. The model assumes the trusted job roster, validated parsed
identities/routes, atomic marker semantics, accurate monotonic clock
ordering, distinct actual processes and reported cancellation
observations. It is not a proof of file durability, OS/clock races,
the secret store, credential confidentiality, TLS/network policy,
URL/JSON parsers or arbitrary timing/concurrency after a final
observation. An already-sent request is not retractable. The transport
receipt and the supervisor completion are separate time checks; these
formulas do not claim the full later parser/worker result is always
returned before the earlier grant expiration.

The four source inputs reviewed at
`e8949225671493b9778468cf47d5a5017685f50476a6e45b7b1ae3429d487c02`
(tree independently matched to remote candidate
`3da816c0241d171aa2363a84689b41e66c67c53b02dadd2b0774f81a85ea9986`)
and the independent model have these fingerprints:

| Input | SHA-256 |
|---|---|
| Root isolation | `ea3963c4d81019ffb4a3a0b84032084db52264febf8e49288d127be07d0c499b` |
| Scope preflight | `074ca3f5a8a6150cfcf0169234b4132d6f29964f9e5169124cba6d86b4de3ea9` |
| Pinned local source | `4c2339b9df77cabfe0959c44cce9638ef9a283be924a5d760ef031198282676b` |
| Paired supervisor | `de1b05fb46057ad19103792187d6d09266b686195b5ae3b53fc93f03ee7e3a74` |
| Scoped grant model | `77737b89d188e410eae876bbc3d6df0808becd60096982d151463a30b6ff5a81` |

Both the independently selected Z3 4.8.12 and 5.5.0 completed the
whole 19-model suite, 204 unsatisfiable model obligations and 125
satisfiable controls in their expected per-model order. Existing
direct source/unit, rootless/runtime, loopback TLS and publication
rehearsals remain separately required. No SEC-03/08/09 engineering
or deployment gate closes merely because this abstract model passes.

### Exact third-continuation hosted proof and coverage observations

At main `e655d34ea7800e1e4cbc9ab065bb2478751e18311cffd92222aaf9b5f588e1d1`,
[Reference #79](https://github.com/mkusaka/renovo/actions/runs/52980575192)
completed its
[verification](https://github.com/mkusaka/renovo/actions/runs/52980575192/job/164038474569),
[coverage](https://github.com/mkusaka/renovo/actions/runs/52980575192/job/164038474086)
and
[fuzz](https://github.com/mkusaka/renovo/actions/runs/52980575192/job/164038474390)
jobs successfully. The observed verification log showed the then-current
15 SMT files (123 unsatisfiable obligations and 93 satisfiable controls),
18 standard/one separately preallocated Kani harnesses successful
(19 separate 1/1 summaries) and Verus 14 verified, zero errors.

| Coverage dimension | Covered / total | Observed | Floor |
|---|---:|---:|---:|
| Lines | 50,295 / 54,240 | 92.73% | 85% |
| Functions | 4,660 / 4,949 | 94.16% | 85% |
| Regions | 63,019 / 70,145 | 89.84% | 80% |

The separately required main CI and native preview on the same revision
were also successful (see [the recovery record](../docs/recovery.md#third-continuation-hosted-native-recovery-at-exact-main)).
At 14:30 UTC the pinned Reference compare job remained in progress;
no result is inferred for that step or any later commit. New local
harnesses/models documented elsewhere are not retroactively included
in these hosted counts.

#### Calendar semantic partition follow-up

For the same unchanged production `453de170…` calendar, two optional
semantic targets split the computation at midnight UTC:
`gradle_calendar_date_equivalence` independently compares the Gregorian
date and `gradle_calendar_offset_equivalence` independently adjusts the
date's midnight by the local clock and timezone. Their symbolic
generators use an arbitrary `u16` year and `u8` other numeric fields
converted to `u64`. Every basic-valid calendar is representable in
those widths, and the successful full-width safety harness separately
proves rejection of every invalid basic field. Thus the partition does
not exclude a valid calendar; full semantic equivalence would require
both successful obligations with the proved invalid rejection.

The date target reached CBMC with production source unchanged and
harness SHA-256
`a7541cc2a4051f879b27bab411a4b3c38fc001e950b7f15e7971d3ee12dd81e7`,
but the shared 90-second deadline ended it (exit 124). The following
offset target did not run because the first target stopped. There was
no observed counterexample; neither split target is a successful
symbolic proof. Both are opt-in, outside the 21 successful Reference
standard harnesses.

A subsequent independent concrete midnight test ran **all** 2,987,160
calendar triples in the basic-valid 1970–9999 year, 1–12 month, 1–31
day finite domain. It compared the direct production implementation
to the independent Gregorian formula and independently required the
2,932,897 valid midnight values to progress exactly one day each from
Unix epoch to the final midnight. All passed, including the invalid
day-of-month combinations. The same official Rust 1.101.0 standalone
binary also replayed the prior 69,120 arbitrary boundary
date/time/offset combinations: 2/2 tests passed in 0.72 seconds.
This is complete concrete midnight-domain enumeration, **not** a
full symbolic timezone/calendar proof. The extended standalone
harness SHA-256 is
`de7fecdc735e55f3bcef3e1c0d018f7278669f809c225ced8658b6d87b3ba9dc`;
the earlier successful calendar safety function/import was unchanged.
The new exhaustive test runs in the ordinary direct replay alongside
the smaller date/time/offset regression.

```sh
bash verification/kani.sh gradle_calendar_date_equivalence
bash verification/kani.sh gradle_calendar_offset_equivalence
# Both optional targets currently lack a successful symbolic result.
```

### Fourth-continuation hosted proof and coverage observations

The exact main `3da816c0241d171aa2363a84689b41e66c67c53b02dadd2b0774f81a85ea9986`
[Reference #80 verification](https://github.com/mkusaka/renovo/actions/runs/52982444386/job/164044657590)
completed successfully: the then-current 17 independent SMT files
(155 unsatisfiable obligations/106 satisfiable controls), 19 standard
Kani targets and one separate preallocated target (20 independent
successful one-target summaries), and Verus 14 verified/zero errors.
[Coverage](https://github.com/mkusaka/renovo/actions/runs/52982444386/job/164044657562)
also passed:

| Coverage dimension | Covered / total | Observed | Floor |
| --- | ---:| ---: | ---: |
| Lines | 51,378 / 55,471 | 92.62% | 85% |
| Functions | 4,753 / 5,049 | 94.14% | 85% |
| Regions | 64,217 / 71,573 | 89.72% | 80% |

[Fuzz](https://github.com/mkusaka/renovo/actions/runs/52982444386/job/164044657611),
main CI and both native recovery jobs passed, but the separate compare
job in the same Reference workflow actually failed
`ecosystem_literal_more_oracle.py` and `public_replay.py`. See the
[recovery and corrected replay evidence](../docs/recovery.md#preserve-reviewed-gocargobundler-companion-holds-in-the-public-replay).
The hosted workflow as a whole is not green. Later local proof/model
additions are not retroactively counted in these observed results.

### Exact GitHub Actions reviewed tag decision candidate

The [standalone production candidate](../src/planner/action_tags.rs)
extracts the four existing numerical GitHub Actions tag boundaries
without copying parser or planner state: exact JavaScript safe-integer
components, floating major/minor line advancement, higher numeric
precedence or longer equal observed tag tie-break, and the first
existing label at original-or-higher precision. The planner supplies
the already parsed versions, literal label formatting and occurrence
lookup in the reviewed catalog. Invalid precision outside 1–3 returns
no label; it is not reachable from the admitted numeric parser. The
first-present selection is an allocation-free iterator; it neither
formats a missing tag into an accepted occurrence nor considers lower
precision. The numerical predicate is only used when the existing
planner calls its floating-major/minor branch.

The [direct standalone harness](github_action_conditions.rs) checks
arbitrary full-width `u64` components and current/target version parts,
arbitrary `usize` precision/label lengths, all observed precision bits
and version-order outcomes. Its independent truth table checks exact
selected level, callback order, number of lookup calls, rejection of
invalid precision and no earlier or lower precision occurrence. It
compares version progression to pair/major ordering and checks the JS
upper bound with widened arithmetic. No proof is claimed for
the surrounding Rust SemVer/label parsing, reviewed catalog
provenance, grouping or actual upstream state.

Official Kani 0.69.0 / CBMC 6.11.0 on the unchanged pure candidate
source passed 0 of 400 checks (one reported unreachable), one harness
verified, 5.59187 seconds at unwind 4. The tool warned about
unsupported caller-location/foreign-function constructs but reported
all reachable checks successful. The official standalone Rust
replay additionally passed three tests, including 9,168 independently
checked concrete flag/version/length cases. The standalone driver
uses matching Rust 2024 flags; an initial harness-only old-edition
array-iterator compile failure was corrected using explicit copied
iteration, not by changing production code.

| Input | SHA-256 |
| --- | --- |
| Extracted production candidate | `e854fe641ebaa61051bf3177fa27f305483255d8228f040bfe68fbcb9b850d81` |
| Direct GHA harness | `c20a59b0b1f6b5d63b4b072e7f89e6e5f41d07d66a845b3dfb251fe5d19744dd` |

The extraction starts at fixed source
`5c4958ccd0b041e57c2e4ff9917c977c58f5409779ebda245ac49030e51c5ee5`.
The whole-project integrated Rust/Clippy/reference rerun remains
required for the modified planner call sites; success of this pure
harness does not establish that larger integration. Pinact's new
remote min-age check was blocked by the anonymous GitHub API's 403
rate limit; the pre/post existing action pin lines were independently
byte-identical. No new actions were added, and no pin change or
successful new Pinact remote check is claimed.

```sh
bash verification/kani.sh github_action_tag_conditions
```

### Exact shared Node LTS UTC schedule and candidate conditions

The [production Node LTS module](../src/node_lts.rs) is the fixed
pure UTC-second schedule used for stability/candidate decisions. Its
direct source must be supplied by the independently verified Node
feature at
`b30a4059df90e448dc004f1d39325530488d3cd12f5d6a8946338e66059b41a9`
before running the registered proof/replay. The proof does not add a
second production copy of that module.

The [standalone harness](node_lts_conditions.rs) compares all
arbitrary full-width `u64` major numbers and timestamps with an
independent finite schedule conversion, proves exact start-time
strictness, unknown major rejection and monotonic stability for
later observations. It checks every Boolean presence, prerelease and
ignore-unstable combination together with arbitrary full-width
current and next majors/time, comparing to an independent truth table.
A stable allowed next, ignore-disabled filter, or absent/unstable
current with the same unstable major follows precisely the reviewed
policy; different unstable lines are held. It does not assume that
the overall candidate set grows monotonically in time, because an
unstable current becoming stable can remove prerelease candidates.

The independent table is the 13 ISO dates extracted from pinned
Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`,
`lib/data/node-js-schedule.json` SHA-256
`50fe35a4df02398f741fdffbc666aceca323fcdb7f46d05af93145bf610d0049`.
Python's independent UTC datetime conversion reproduced these exact
start seconds. This checks a fixed reviewed data schedule, not future
release dates, local clock/timezone conversion, SemVer normalization,
registry provenance, planner grouping or runtime authorization.

Official Kani 0.69.0 / CBMC 6.11.0 directly imported the unchanged
Node source and reported 0 of 133 checks failed (one unreachable),
one successfully verified harness, 10.490622 seconds at unwind 14.
The standalone driver was run with Rust 2024 flags, as for the Gradle
and Actions sources. Unsupported caller-location/foreign-function
warnings did not yield any reachable failed check. Official Rust
1.101.0 separately passed two direct tests, including 55,473 concrete
schedule-time/later combinations and 714,384 candidate/flag
combinations (0.09 seconds). The independently verified C feature
also recorded Ohm 570/570, fixed actual 32 Node source/native
observations and 56 Actions observations, separately from the proof.

| Input | SHA-256 |
| --- | --- |
| Node LTS production source at b30a4059 | `ae4e918f288f3d8178d57f12a80720a83bd0da40c120612ded543611f04c620d` |
| Direct Node harness | `555a8215887bc28248e92334fe1639d80689a56103689df059be6d32c7c0f287` |
| Pinned upstream Node versioning interface | `de19fa0a92cba687bc1e1b45f04e570ecae137cca47beb3db48f615d21ab07c7` |
| Pinned upstream schedule lookup | `12bdce0516c656ef94bb1698ca2a769c5c727d1e3134763efcaf3a21d78dfddb` |

No action pin lines changed in this workflow-only registration; the
anonymous remote Pinact check had already hit its explicit rate limit
during the preceding registration, so no duplicate request before reset
was made. The exact existing pins were compared unchanged locally.

```sh
bash verification/kani.sh node_lts_schedule_conditions
```

### Independent reviewed Cargo/Bundler exact companion ownership

The [production owner inventory](../src/providers/reviewed_companions.rs)
records one canonical matching pathname or an ambiguous owner per
directory. An additional matching alias makes that directory
ambiguous; it does not replace the first path or authorize another
path. Cargo chooses the nearest recognized sibling/ancestor lock. A
Gemfile chooses its exact sibling lock or, only if that sibling is
absent, the repository-root Gemfile.lock; intermediate ancestors do
not substitute. The [committed-tree
guard](../src/git/solver_companions.rs) separately collects the same
owner evidence from the unchanged base, then checks the changes
include the matching path. An ordinary manifest-only write cannot
leave the corresponding lock stale. A path present in a Git diff is
not by itself validated artifact or receipt authority.

The [independent paired owner model](paired_owners.smt2) checks 25
obligations:

- A new unique observed directory records the exact path, a second
  observation makes that key ambiguous, and further observations
  cannot repair the ambiguity. An ambiguous owner cannot be selected
  or treated as absent.
- An arbitrary finite Cargo ancestor walk starts with an empty
  visited prefix; each step preserves absence of all earlier
  directories and decreases the remaining depth without skipping a
  nearer found owner. Missing root/nearest exact/nearest ambiguous
  cases stay distinct. An exact paired path must be in the actual
  change set; a different ancestor path cannot satisfy that demand.
  Repeating the same check for multiple selected owners does not turn
  partial pairing into complete pairing; an ordinary empty-change
  case accepts only an exhausted absent chain.
- Bundler exact sibling precedence, root fallback only on absent
  sibling, both ambiguity rejection points, exact selected path rather
  than other ancestor, and repository-root same-slot identity.
- Delimited path prefixes exclude longer similarly named siblings and
  include actual descendants. The mathematical lexicographic interval
  case uses a proper-prefix or known first-mismatch byte and the fact
  that a true matching root shares the compared prefix bytes. A
  non-prefix candidate must lie on the same side of both endpoints,
  not between the lower-bound prefix and a true matching root.

Thirteen satisfiable controls include first/duplicate inventory
records, a continued Cargo ancestor traversal, exact pairing,
nearest ambiguity even with a valid more-distant lock, an absent root,
Bundler sibling precedence with ambiguous root, root fallback,
unrelated intermediate lock, rejected substitute path, a true
descendant and first-mismatch candidates on both ordering sides.
Normalized recognized lock identity, actual valid path components,
authenticated immutable inventory, correct byte lexicographic order
and complete changes set are premises; this does not prove Rust
BTreeSet lower-bound lookup, BTreeMap, directory parsing,
case-fold/alias implementation, Git traversal, lock completeness,
receipt provenance or filesystem effects. In particular, the final
lexicographic query is the first-mismatch mathematical lemma, not
a symbolic proof of the Rust standard library sorted range operation.
The existing complete path and runtime regression tests remain
independent requirements.

The [reviewed E source](../docs/lockfile.md#reviewed-cargo-and-bundler-companion-ownership)
at `a07a9e011f73e691fc3567b017e853409c67da7db3054ab936441f33fe599296`
passed official targeted 90/90 and Clippy; six synthetic root/nested
ownership scenarios, stale ordinary/hidden committed lock/generic
stage/restore holds, independent paired positives, unrelated paths and
wrong ancestor checks. The actual Cargo 1.101.0 offline inert directory
source compared real generated/locked bytes, stale original lock
denial, exact regenerated lock and repeat; no real Bundler solver
installed, so that side remains pinned source/checked synthetic pair
evidence. The exact public fixture corrections independently retained
matched plan identities and required the ordinary hold; see recovery
evidence. These observations are actual native/SDK checks, not model
results.

| Input | SHA-256 |
|---|---|
| Reviewed companion production (E fixed a07a9, unchanged wave5 `83b578e3`) | `b376e52b316e37afc5c44720cd015a47f77ac4cb6bfde3ffe3e2c0d8e2f5e424` |
| Committed owner guard (same sources) | `4c11a180cb25a99b58c9f65b0fdb264af72f2335f9c7e4902fb1f7bb3b833f33` |
| Paired owner model | `7fe965c6ea563b1a92a0f3d388aae7cc0662c1fe72fec0a9f576cbed3beaaa83` |

Both Z3 4.8.12 and 5.5.0 completed the full 20-model runner:
229 unsatisfiable independent model obligations and 138 satisfiable
controls in expected order. No production proof count or final
authorization gate follows automatically.

### Independent explicit NuGet leaf branch roster and exact pair

The [production sealed
proposal](../src/lockfile/nuget.rs) can only be constructed by the
existing receipt/archive and bounded leaf verifier. The
[local branch roster guard](../src/git/nuget_leaf.rs) verifies the
actual committed base/contents of its supplied project, lock and
allowed ancestor props, builds a case-folded table for reviewed
paths and ancestor prefixes, and checks every captured tracked path
against it. Only regular valid paths without hidden relevant project,
lock, config/import/metadata inputs are admitted. A supplied reviewed
file cannot be hidden under another reserved input path. The
[exact checked tree constructor](../src/git.rs) then independently
rechecks HEAD, reads the immutable base into a private index,
matches the original blob/mode/path record and replaces only the
selected reviewed file and lock blobs, preserving their regular
modes. The local checked branch is not generic staging/restore
authorization.

The [independent local NuGet roster model](nuget_leaf_roster.smt2)
checks 24 obligations:

- Normalized prefix map insertion preserves the first exact spelling;
  shared identical prefixes are valid and differently spelled aliases
  cannot be added under the same folded key. Other keys are unchanged.
  An inductive prefix walk cannot admit a reviewed alias or skip an
  earlier mismatching actual-path prefix.
- Tracked path admission requires the supplied regular/ASCII/path
  predicates, all-prefix equality, no forbidden component or reserved
  parent, and no unreviewed reserved basename. A failed scope row
  cannot be converted to whole-roster success by another allowed row.
- The sealed distinct two-change map contains exactly the selected
  project and recognized lock, both covered by the original roster
  (2–10 inputs). Whole capture equality binds each supplied blob and
  both rosters to the exact immutable base, and full actual-tree
  admission must succeed. A moved HEAD or wrong old blob still holds.
- A successful indexed pair only changes its two exact selected
  blob identities, not an arbitrary other entry or any original
  mode identity.

Nine satisfiable controls cover first/equal prefix, same-folded alias
denial, eligible unrelated code, hidden reserved path and parent
denials, exact two-slot proposal, wrong immutable base, and a real
two-entry change with another unchanged tree entry. The model
assumes independently reviewed parsed normalized paths and prefix
identities, reserved-name classification, exact capture results,
complete immutable Git tree enumeration, validated sealed receipts
and cryptographic blob identity rather than proving those actual
Rust/OS/Git implementations. No file/crypto/live credential
or arbitrary concurrency theorem is claimed; existing explicit
CAS/recovery models have separate bounds. Generic stage/restore
holds remain actual API regressions, not consequences of these
independent formulas and not a claim of an implemented explicit
restore operation at this revision.

Exact native feature source
`0e8d74bbc69c36a83e5f1701cc5af1d0bcb77b0689e71e066ac12129190e9de8`
has these fingerprints:

| Input | SHA-256 |
| --- | --- |
| Local NuGet leaf branch roster production | `5a000d80895b76f6521557dc146a58eb321fcc4570feda193852d6bd67eee848` |
| Sealed NuGet leaf verifier production | `d20f462ede390937d82455d1860549beaf3c54e2418271ffb3e9390064e9ccec` |
| Git checked tree source | `f449f8cba57044738ca6997393fcfd80b68f5bfed5c504e74b523fb2801a6bbf` |
| Independent roster model | `d8b1c666a2cc970081a8055f56e887942285515f93fcc5069c65c19c49799383` |

The E evidence at `797a5dc493dffabd1be18878be128d5436ad3d78cccda90aaea7b3272da0223a`
separately established official Rust 41/41, one preexisting
Cargo/offline skip, Clippy passed, Python 3.12 and 3.13 each five
static cases. SDK 10.0.405 created eight independent old/reference
locks, four native read-only exact/frozen pairs and eight holds;
four explicit native local branches matched Git bytes (including
unchanged props), four same-commit retries, four fresh locked SDK
restores of committed output, four generic-stage holds, four local
withdrawals and four generic-restore holds. Native debug SHA-256
`b9b183a33491352e72b6151761ff68c6ae7ff1b0bb5db3bf7ec33f6b6571ba45`.
All are isolated synthetic local feeds/inputs; production
publication and the future explicit restore route remain distinct.

Both Z3 4.8.12 and 5.5.0 completed the full 21-model suite:
253 unsatisfiable independent obligations and 147 satisfiable
controls in their expected per-file order, without claiming any
additional direct production source proof.

### Exact composite release-age and finite-review conditions

The [pure release-age condition](../src/planner/operations/composite/condition.rs)
and [finite review conditions](../src/planner/operations/composite/intent/condition.rs)
come directly from the fixed independently verified composite feature
`9c1d0443e74b74aff5b1f04c97a2e1f4783b5d1fadecca8c14e91160eaa7e22b`.
They are required source inputs; this registration retains no duplicate
production source and must be combined with that feature before running.
The [standalone harness](composite_conditions.rs) compares the actual age
predicate with an independent widened `u128` deadline (`published + age`)
for arbitrary full-width `u64` timestamps, threshold and optional evidence.
It verifies disabled zero age, missing and future holds at positive age,
exact inclusive elapsed-time admission, monotone release from the hold as
time advances and monotone hold as the configured minimum age increases.
No `assume` restricts the input range. The separate complete/preview
condition is verified for arbitrary full-width `usize` group counts and
both scope and operation-coverage Booleans: positive review implies at
least two members and complete scope, and positive operation preview
additionally requires independently checked operations. Increasing the
count alone cannot make an incomplete scope or unchecked operation
complete. These conditions are not proofs of scope derivation, registry
observations, group membership identity, authorization, publication or
execution; no such operation is invoked.

Official Kani 0.69.0 / CBMC 6.11.0 directly imported the fixed production
files with matching Rust 2024 edition and unwind 2. Verification reported
**0 of 39 checks failed**, one harness verified (1.5407273 seconds), with
no failed or reported unreachable check. The only compile diagnostics were
standalone `cfg(test)` and verifier feature-registration warnings, not a
failed assertion. Official Rust 1.101.0 separately passed three tests,
including an independent 9,072 concrete age and 100 finite-intent
combinations at zero, inclusive boundaries, full-width and missing values.
C's separate fixed-source verification (Ohm 562/562, Clippy, pinned actual
source/native 10/14 and 28 negative observations) is not the direct proof.

| Input | SHA-256 |
| --- | --- |
| Composite release-age production source | `05272afde0ad4a0dd1a498200ae0c94cf0443050ebdf56c4551acbac5e54609c` |
| Composite finite-review production source | `d3f94949b5a440ee4032ef98930d80f3cd33a6c1a37d70e5e1f7427769e12830` |
| Direct standalone harness | `af37509ee6cadccc8eca053888e22c4fda052978e1747154c321e75f40df168c` |

No workflow action pin line changed in this harness registration. The
prior anonymous Pinact remote query reached its rate limit and is not
claimed successful for this edit. The existing fixed CI setup is reused.

```sh
bash verification/kani.sh composite_review_conditions
```

The subsequent explicit local NuGet recovery implementation at
`68c2c5bc510484a37f61a61dd7364cf7f1f3df212d6afee1b297167f977af5b4`
(`src/git/nuget_leaf.rs` SHA-256
`07b290cc9044ce7f013558a023290c4b7901841c54a8f0f6f9b2319977501fc0`)
adds `check_candidate`: it reads the whole raw staged diff, requires
unique exact selected paths with regular and equal before/after modes and
status `M`, then checks exact independently sealed candidate blob bytes.
The earlier abstract two-path/mode/byte obligations give a matching design
invariant; they do not prove this parser, Git diff semantics or real Git
CAS. The separately verified native 58/58 (one pre-existing offline-worker
skip) and Clippy result at this exact source, actual SDK 10.0.405 recovery
of four prior withdrawn candidates, four same-commit restore retries and
four continued generic-stage holds are recorded in [the native NuGet
verification](../docs/nuget.md#explicit-reviewed-local-recovery-verification-record)
(evidence-only follow-up `d90a6ab66f0fb242600c3daf4035505bdf1a4bdaa3f521cfed6aeae9f696231d`).
These are additional concrete local recovery evidence, not a new direct
production proof or permission for general remote stage/restore.

### Immutable snapshot literal guard memo equivalence

The [independent memo model](unlocked_memo.smt2) accompanies the
immutable-snapshot guard optimization candidate
`6ebd4b481a01a8a0cf6f941f316e0525203687ff401565d941d2e5eb4e5fc5dd`
([production memo](../src/planner/unlocked_scopes.rs), SHA-256
`cdc5682a2ca8f3efcb5205a0a04777a64e6cc7147e08ed4009a49a49a71b283d`;
planner call-site source SHA-256
`156a2afc8158aa0a12136db77fb3f17abc691b0514799d5ed35dc4d94be99923`).
An arbitrary exact project key's uncached admission is a deterministic
Boolean in one immutable snapshot. The invariant is that each checked
key's original guard passed; the model verifies equality to the uncached
answer, preservation of this invariant at an arbitrary witness key,
no insertion on denial, exact-key-only change, cached hit idempotence
and same-key retry, as well as unchanged admission on distinct keys.
A new planning call uses a fresh empty memo even if the new snapshot's
answer differs. The separate Cargo single-root flag preserves the exact
root path test before cache reuse, and the two manager-specific memo
states cannot union their admissions. The satisfiable controls include
true and false admissions, cache reuse, distinct paths with different
answers, an example where incorrectly reusing a stale snapshot would
admit a denied key, and independent manager decisions.

The arbitrary witness is a pointwise induction premise, not a fixed
example array length. Both official release Z3 5.5.0 and the independently
selected distribution Z3 4.8.12 returned **18 unsatisfiable obligations and
7 satisfiable controls** for this model (SHA-256
`d2a4b2778210f7dd4cfe6e946dab81e7ae17448d590f33cc38f6912002f76d7d`).
The complete 22-model registered suite passed on both versions with
271 obligations and 154 controls. This mathematical equivalence assumes
exact path identities, deterministic uncached decisions and one immutable
snapshot; it is not a direct proof of the Rust borrow system, TOML/MSBuild
parsing, alias canonicalization, runtime memory behavior, or the modified
planner. Production regression tests and identical paired native report
bytes/exit/denial evidence remain separate required checks; performance
must be measured on exact before/after builds, not inferred from the
invariant alone.

### Independent Go leaf full-tree roster invariant

The [Go leaf roster model](go_leaf_roster.smt2) accompanies the verified
explicit local branch feature at
`4a1c4ccf470c83742c6c4a157504a63e53b5881ae7a54e2ac44779814894a261`,
[production roster](../src/git/go_leaf.rs) SHA-256
`b5d340869fd5589fa1535efc8bf041a82369b418d3d9a76ba79bc1ffbf97cbd0`.
For each equal normalized prefix key, the independent transition distinguishes
absent, directory and file entries and verifies that only a directory with
exactly equal spelling can be visited again. A differing alias, duplicate
file or file/directory ancestor clash cannot enter a successful roster.
New entries preserve exact spelling and file kind. The allowed path length
bounds each prefix name charge to `2*512` bytes, ruling out saturation even
on 32-bit arithmetic; newly stored original/folded name bytes conserve a
nonnegative 8 MiB budget, existing directory reuse does not charge again,
and insufficient budget holds. The independent reviewed/unreviewed
eligibility partition also holds reserved parent/environment paths and Go
sources outside the exact module scope, while preserving unrelated ordinary
documents. The complete-path count step proves `reviewed<=tracked<=4096`
and at most two distinct sealed identities. Successful complete admission
requires both exact identities, exact captured base/bytes and the whole
declared eligible tree. Two proposal entries are not a promise of two
modified blobs: the pre-existing-target sum may validly be byte-identical.

This is a pointwise abstract transition model of an arbitrary normalized
key; ASCII folding, `valid_path`, portable-name classification, exact
module scope, parser results and Git capture are explicit premises.
It is not a direct proof of the Rust BTreeMap, native path parser,
cryptographic hashes, actual Git tree traversal, allocator overhead or OS.
In particular the production `admit` can insert earlier prefixes before a
later prefix rejects. The full check aborts immediately on failure; the
model deliberately does not assert rollback or a reusable unchanged alias
map after such a failure. The independent negative and count controls
retain alias collision, duplicate leaf, file/dir clash, budget/count
exhaustion, foreign module source and incomplete identity cases.

Both independently pinned Z3 4.8.12 and 5.5.0 returned the complete ordered
**26 unsatisfiable obligations and 12 satisfiable controls** for this
model (SHA-256
`0dd8870ad4cc2abd36df5da3bc8040194261f02f8c8f0fba29b8c45e6addaac6`).
The registered combined 23-model runner then passed on both versions
with 297 ordered unsatisfiable obligations and 166 satisfiable controls;
its per-model result lines were identical. This is combined mathematical
model evidence, not additional native source or runtime proof.
The actual independently verified native source/evidence
`f8ba4035aeaba0c88b127d797e672b6df54e3a01ea6ffd12d80551fa113ac206`
records official Nextest 60/60 (targeted integration and pure tests;
550 filtered/historical skips), Clippy, dual Python fixtures and actual
Go SDK 1.27.5 local-only four exact reviewed local branches across
SHA-1/SHA-256, four exact committed pairs, four same-commit retries,
locked fresh SDK repeats and ordinary/alias/extra module/remote-stage
holds. [Native evidence](../docs/go-leaf-local-branch.md) and explicit
local branch/receipt tests are separate from the mathematical model;
no remote publication, general Go graph or worker/runtime proof follows.

### Independent bounded Swift raw scanner and nonoverlapping splice

The [independent raw spans model](swift_raw_spans.smt2) accompanies fixed
Swift exact preview source
`4a1c4ccf470c83742c6c4a157504a63e53b5881ae7a54e2ac44779814894a261`,
[production Swift verifier](../src/lockfile/swift.rs) SHA-256
`814412d3fe74fff43d923849b35a46655aed40e75bd85ddd1ed56a975f25d352`.
The bounded mathematical scanner tracks input index/depth (at most the
actual caller's 1 MiB), quote and escape state and ≤64 emitted pin
spans. A ghost last-emitted end makes the interval invariant explicit:
accepted scanner steps preserve nonnegative bounded depth, escape
implies a string is active, quoted braces and escaped quotes never act
structurally, emitted spans are nonempty, within the source and after
or at the previous emitted end. Closing underflow and exceeding the
pin count are held; the next byte and depth increments fit even a
32-bit index within this bounded source. This is an inductive
per-byte mathematical model rather than a fixed small example array.
The production prior strict JSON parse, exact root-key shape, raw row
and semantic row equality and independently selected pin identities
remain separate premises. The scanner alone is not a proof of JSON
syntax validity or complete source pin correspondence.

The separate raw splice transition assumes exact source/output bytes,
valid UTF-8 boundaries and one proposed edit at a time. It requires a
nonempty in-bounds range at or after the previous cursor, advances the
cursor strictly, preserves all previously copied bytes and the current
untouched source prefix exactly in order, appends replacement bytes
only after the prefix, and preserves the untouched tail when finished.
A length-delta invariant composes across an arbitrary number of accepted
edits. Invalid UTF-8 boundaries, empty/reversed ranges, overlapping
ranges (including equal-start nonempty edits) and out-of-bounds ends
are rejected. Mathematical array witnesses represent arbitrary untouched
bytes; this does not prove Rust String allocation or parser behavior,
cryptographic receipts, actual SwiftPM resolution or remote writes.

Both independent Z3 4.8.12 and 5.5.0 returned the exact ordered
**27 unsatisfiable obligations and 13 satisfiable controls** for this
model (SHA-256
`0e30ea5fc493eed66d2eabacde63a54fb833793664ff4b1198d52003cd713db7`).
The complete 24-model registered runner then passed on both versions,
with identical per-model result lines (**324 obligations, 179 witness
controls**). The actual native source/evidence at
`f8ba4035aeaba0c88b127d797e672b6df54e3a01ea6ffd12d80551fa113ac206`
records focused official Nextest 60/60 and Clippy, actual pinned source
nine inputs, four admitted exact native byte pairs and five deliberate
wider holds, four ordinary patch holds and empty replans. This separate
[exact preview evidence](../docs/swift-exact-pin.md) does not assert full
SwiftPM resolution, and the abstract model is not a direct production
source proof. Any subsequent extraction and bounded direct scanner or
splice harness is independently verified before claiming such proof.

### Independent exact reviewed local pair / candidate inspection

The [independent finite reviewed-stage model](reviewed_stage.smt2)
accompanies the verified local typed stage/restore source
`fbc7bba1e1e16858b7dd2f374558dc65f4f737c059465c2b53793d9bfd784c3c`,
[production exact pair inspection](../src/git/reviewed_stage.rs)
SHA-256 `ed267e59a5039899388a499bc5869809126c2fe88692ddcea7a6b56f246df173`.
It models exactly two distinct sealed proposal keys, both present in the
original map, with at least one changed value. Expected modified paths
are precisely those two keys whose new bytes differ. An unchanged Go
checksum pair may cause just one modification, but both candidate
blobs (including the unchanged lock) must still equal the sealed input.

The finite raw record model separates framing, exact field count,
regular old/new identical mode, strictly `M` status, membership and
uniqueness. Once the expected roster has at most two paths, an arbitrary
longer list cannot pass: three distinct accepted entries would require
three distinct path identities in the two-key set. A complete admitted
list equals exactly the changed set, never a missing/extra/duplicated
path or a change of mode/status. The identity model uses a common
40/64-character width, lowercase-hex and nonzero constraints for the
base/tree/commit. Individual live and parent/tree checks and both
observed blobs remain mandatory in the admitted result. Observations
before and after are not a continuous concurrent lease, remotely
verified approval or authority for a future write.

Both independent Z3 4.8.12 and 5.5.0 returned the exact ordered
**20 unsatisfiable obligations and 11 satisfiable controls**
(SHA-256 `bc32dc39681bb77a2670c4a695663e054b162f730953c5567fd58adc4aa2d8f0`).
The full registered 25-model runner passed on both versions with
identical output SHA-256
`32486c28398269746345503615381342e36bb0ccab023da72c3b01dca2e10d4b`
(344 obligations, 190 witnesses). One valid modified path, two modified
paths, exact SHA-1/SHA-256-width observations and an accepted read-only
check without publication authorization are satisfiable controls;
framing, duplicate/mode, byte and live-check failures are separate
negative controls. The source's strict UTF-8/NUL/header parser,
independent receipt creation, Git-produced object IDs and actual blob
reads and OS/ref compare-and-swap are distinct native/trust boundaries,
not formal consequences of this typed abstraction. Follow-up direct
production-source proofs of extracted pure helpers are separately
pending, not claimed here. The separate verified native evidence at
`1c0f0eaa95ff56145f9371bf18e569f60e0e95b7f7292105d506bd6f15f2921a`
records native 96/96, Clippy, actual local .NET leaf reviewed check and
restore, Go exact local staged/restore four cases including the
unchanged sum path, and four graph candidates/frozen matches.

### Exact composite bucket, raw-pin floor, branch membership and maintenance conditions

The next four independent direct finite/full-width harnesses import these
fixed, independently native-verified C production pure files, without
copying them into the tracked proof source:

| Production condition (independent verified commit) | SHA-256 |
| --- | --- |
| `composite/bucket.rs` (`51c0bf3f3ea1a2f3e62d89a7116cfaf13c6f687faff9e30ede3b361d0d412908`) | `fb71417ff4c50a484470aebbc0ea4d0baf998ba0f59d908bd06e5a656a41f925` |
| `composite/raw_pin/condition.rs` (`e314fdc76daba11316cbf76828dcf4a552439a5935f7876862a56caf16fab628`) | `e6292bfc17381f6dbc915ed5252b802a2af47de35e1ecd785987ea239f0709f5` |
| `composite/branch_scope/gate.rs` (`8cc6374f86c422e0f222a52add9ef2f25d7ffa7dcfe36e13c13d8eea404dc000`) | `f7473a2201a95486ff718a7bd56c94fb60b1e80bc0c308d8a5ba68aa25bc43cf` |
| `composite/maintenance_branch/condition.rs` (`212535a33415c0674c6d07f06171376d838e9eb7595f464bc1c415eb96d2ac74`) | `688bb1f6175117acceff81b9c72c134199d154a59441cab8f3eb3df445a9f67f` |

Bucket/raw native fixed comparison: Ohm584/584 + Clippy, mixed actual
10/16/10 negatives and raw29/53/20 negatives. Branch scope: Ohm588/588
and Clippy plus pinned actual major16/16, separate32/24/6 negatives.
Maintenance: fresh native596/596 +13 documented skips, Clippy and
actual22 schedule/2 trust/22 negative observations. Those actual
source/native comparisons are separate, not implied by model checking.

**Direct verified (registered)**, official Kani 0.69.0 / CBMC 6.11.0,
Rust 2024, pinned archive/toolchain, no restrictions excluding full-width
`usize`/`u64` input values:

| Standalone harness | Result |
| --- | --- |
| [`composite_branch_membership_conditions`](composite_branch_gate.rs) | 0/31 failed (unwind4). Known membership exactly nonempty/same typed identity/same raw labels and singleton or explicit group; complete review/operation requires independent checks, and major stage rejects nonmajor when configured. |
| [`composite_bucket_conditions`](composite_bucket.rs) | 0/31 failed (unwind8). All finite major/minor/patch and explicit nonmajor admission partitions. |
| [`composite_maintenance_conditions`](composite_maintenance.rs) | 0/89 failed (unwind2). Full rule-class precedence; exact optional synchronized age `None` when disabled, otherwise max of both full-width thresholds, commutative and monotone. |
| [`composite_raw_pin_floor_conditions`](composite_raw_pin.rs) | 0/69 failed, one unreachable verifier check reported (unwind8). Full-width source arithmetic widened-independent case partition of raw floor and update-kind symmetry/first differing component. No overflow or restriction to known release versions. |

The first three exact harnesses exited 0 in a shared 12-second wrapper
run. Raw floor completed successfully in a separate explicitly bounded
16-second wrapper; the wrapper then returned exit124 before the next
lookup proof completed. **Do not claim that lookup, bounded selection
or the bucket three-item greatest candidate are proved.** An earlier
combined bucket harness encountered an unwind failure in verifier
library static-label string comparison; those finite labels are now
checked exhaustively by concrete controls, while the direct symbolic
harness checks the actual typed decisions without hiding failures.
Another combined raw attempt timed out. Draft additional harnesses in
these same exact files are not registered as required successful proof
lanes. Current source/harness bytes remained exact when the four
listed successful harnesses were run. Official Rust1.101.0 separately
compiled the exact standalone imports and all ten concrete tests
(branch2, bucket3, raw3, maintenance2) passed, including raw lookup and
candidate-selection concrete controls; this is not a symbolic proof
of those uncompleted obligations.

The direct proof establishes only these finite/full-width production
condition functions with caller identity/coverage/floor premises. It
does not establish source parsing, repository membership completeness,
registry responses, authorization, execution, actual lifecycle branch
writes, manager age enforcement or maintenance lockfile semantics.

| Evidence | SHA-256 |
| --- | --- |
| Branch harness | `6f1e550df0ff6bd03039e238632913ea435a47b7c9d8cf5dc726b3d46dd8ca15` |
| Bucket harness | `09023fed878320ad18ee6a505499905f586cc86adcacf6fe04992410ffc37e79` |
| Maintenance harness | `8b4c723b7033abefb89d4ada5c9101715d4db8fa7e130b2ba78a4d13db8a3d2a` |
| Raw-pin harness | `63276711d9873a926fc69fcfa08f8c212ccc7bb0522cbbc1684649a9d2d755b9` |
| [Three direct successful raw console logs](evidence/composite-direct-short.log.gz) | `d164471ea01635c58bb14cad1965c3d8b3c0946ac2f707ac460c33ad49585616` |
| [Raw-floor successful then lookup interrupted console log](evidence/composite-raw-short.log.gz) | `8c6853e4bcc80f6210f9dddeb8ecfb2c851444ff32c064e3ddb086f1904a735e` |

The two console evidence files are deterministic gzip of the exact
verifier bytes; the digests in the table are of decompressed logs.
CI registers only these four proven exact names. Both prior workflow
and new workflow action pin lines are unchanged; the earlier anonymous
Pinact rate-limit remains distinct from this local comparison. The
existing verified source changes above must be integrated before the
new direct harnesses run (no duplicate production source in commit).

### Direct reviewed-stage width/ASCII and regular-mode/status predicates

The exact extracted [production conditions](../src/git/reviewed_stage/condition.rs)
SHA-256 `e0e18357d3590831c18193f2c088198e52c4abfe8e2d1d9591c8c3a520400d9e`
and [standalone harness](reviewed_stage_conditions.rs)
SHA-256 `e30147b73124f1f21efe461567bf1d94326562b060ff02733eafeeb2ea14d590`
are the actual production delegates for the common width, byte and
regular modification fields. Official Kani0.69.0 / CBMC6.11.0
successfully verified only `reviewed_stage_widths_and_ascii_byte`,
**0/50 failed** (arbitrary full-width counts and bytes, unwind2), and
`reviewed_stage_mode_status`, **0/53 failed** (finite representative
nine old/new modes and seven statuses, unwind16). Both verify exact
condition results directly. The same short combined wrapper subsequently
returned exit124 at the additional header harness, so that header,
whole identity loop, raw-path map/set and parser harnesses remain
unregistered **and not claimed proved**. Concrete exact standalone
imports passed 3/3, and corrected native source1011bfdd passed official
Nextest45/45. A separate exact-source Clippy `-D warnings` retry then
actually passed exit0 in26s after the first outer timeout;
see [actual source and validation boundary](../docs/reviewed-local-stage.md).
The independent typed SMT model for the two-path roster has its own
separate proof scope. These delegates do not establish Git oid
provenance, arbitrary remote authorization, OS/SCM snapshots or full
parser/set correctness.

### Exact composite replacement and Action member proposal conditions

The direct standalone [replacement](composite_replacement.rs) and
[Action](composite_action.rs) harnesses include fixed independently
native-verified production sources:

| Production source / verified feature commit | SHA-256 |
|---|---|
| `composite/replacement_stage/condition.rs`, `fada317de90b7b0ac071cd19f69f26d1fbd5703bc98df56d0b64553d5803b566` | `8166289459d9ae1af6f4f51df7715a2cdf1efcca67def3c8e61bf7f4360d743f` |
| `composite/action_stage/condition.rs`, `258535da8c454bf7297da4f16e468af3bb79a5437134b79a58cbcd87d7046f14` | `683ed93f09d493f714e84a624a1bf14c114a594baec181451c458a1490b10472` |
| Replacement harness | `da65c90b6df58497a45956e5e0f985eddf0761ed3c63ca74cbfd42d4d37c765f` |
| Action harness | `1518dfd09d0c5e8531bf96462abc728ac3e75638c152f0ed19d451eaaa1e6c43` |

Pinned official Kani0.69.0 / CBMC6.11.0 verified the exact named
`composite_replacement_conditions` at unwind2, **0/11 failed**. A
source replacement proposal occurs iff at least one of name or raw
value differs, proposed visibility requires unoccupied destination,
and shared destination classification uses strictly greater than one
for full-width `usize`. These are proposal/visibility predicates, not
proof that the ordinary update lane can be suppressed or any actual
source/manifest write may proceed.

`composite_action_member_conditions`, unwind2, **0/50 failed**: the
ordinary update wins over a digest for the same Action whenever
present, both absent yields none, and filtered pending selected members
are not themselves fallback selections. When any ready member exists,
pending chosen members are filtered; the pure member choice and filter
are distinct (not a proof of the caller's complete grouping). The
pending alternate predicate requires a ready selected member and a
strictly later pending candidate over arbitrary full-width indices;
presentation group requires grouped input and more than one final
member. The separate bounded 8-flag highest ready/otherwise highest
pending `composite_action_bucket_conditions` reached `Checking harness`
but the combined wrapper exited124 after its outside33s limit. It is
**not registered or claimed proved**. The other two successful results
precede that interruption. Exact [compressed console](evidence/composite-replacement-action-kani.log.gz) preserves original
bytes; decompressed SHA-256
`091f1199551bfcd03eb92e401f2b75ef2e3673e20acae5383397ccabfc92dbac`.

Official Rust1.101 standalone direct includes passed 4/4, including
40 replacement controls and the Action full finite flags/boundary
counts and 2,304 bounded bucket flag/length controls. The latter are
concrete, not a symbolic proof. Native replacement was separately
598/598 + Clippy, actual20/10/alias1/22 negatives; native Action599/599
+13 documented skips + Clippy, exact pinned11/63 lookup/28 branches/45
members/19 negatives. Neither actual execution, registry semantics,
branch identity completeness, arbitrary consent nor remote publication
is established by these pure predicates. CI mandatory registration
includes only the two independently successful harnesses; action pin
lines unchanged. The fixed native production source commits are
required inputs and are not duplicated in this proof commit.

### Independent reviewed shared-pnpm workspace stage (dynamic roster)

The [independent workspace-stage model](pnpm_workspace_stage.smt2)
accompanies fixed individually native/SDK-verified production source
`647a53b04425b9d92cf332520ddb21e884583b73a13175f0949942778a358711`,
`src/git/reviewed_stage.rs::check_pnpm_workspace_candidate`, source
SHA-256 `241475f74cceb50ac37828bae92d8b1fbc761ce550afc36d112f66a6a321a89c`.
Unlike the earlier two-path pair model, this exact typed workspace
candidate accepts a source-reviewed map of **2..66** changed paths
(one root `pnpm-lock.yaml` plus one to 65 selected package manifests)
only. Every selected key must be an allowed manifest/lock identity,
present in the captured original map, and actually differ from that
original; an unselected original marker or member cannot be smuggled
into the changed set. The mathematical array model treats canonical
identities, selected finite map cardinality and per-entry origin checks
as explicit native input/representation obligations; it does not equate
arbitrary array length with BTreeMap cardinality.

The independently verified arbitrary-point row transition checks exact
record framing/header, same regular mode + `M` status, membership in
the expected changed set, and no prior duplicate. If the prior seen set
is a subset of expected, a successful insertion preserves that
invariant for every arbitrary path identity, retains all previously
seen members, changes only the selected new key, rejects a repeat and
retains state on a failed row. This is an inductive set transition
rather than proof only of two or three concrete paths. Before accepting
the final report, exact seen/expected equality (not just subset) is
required. With separate complete Git diff and exact observed candidate
blob/immutable original bindings, selected paths are exactly the
observed modified set and unselected paths must remain unchanged.
Common exact current base, original roster, parent/tree and live
before/after observations remain premises, not continuous leases or
remote authorization. This is an independent mathematical membership
and boundary model; actual arbitrary-length Rust UTF-8/NUL/raw parser,
BTreeSet/BTreeMap, byte reads and cryptographic/Git/OS semantics are not
proved by it. The previously verified direct primitive header mode and
identity width/byte proofs similarly do not establish that entire
parser/roster loop.

Both independent Z3 4.8.12 and 5.5.0 returned the exact ordered **16
unsatisfiable obligations and 10 satisfiable controls** for this model,
SHA-256 `12f980508cf7ecaef9b8f68d4d950252ba3c2143a06c18a6af4508b2d7b0b0f1`.
The complete registered 26-model runner passed identically on both
solvers (**360 obligations, 200 controls**), output SHA-256
`2da2ac3f91cef5747866afa2dece7459af78da6f61a8973dac4c931c03ff4ea1`.
The satisfiable controls include both allowed count extrema (as checked
finite map cardinality input), a fresh expected member, a duplicate,
unknown path, mode-change, missing or extra final path, unchanged
candidate and read-only stage success without publication authority.
Separate actual E native/reference evidence at `647a53b0` and its
docs-only follow-up proves focused native142/142, Clippy, fixed pnpm
11.29.1 actual local reviewed/frozen/withdraw-restore/generic-held
rehearsals on five cases (three observed four-path candidates, two
observed two-path candidates). It does not claim actual exhaustive
N=66 workspace exercise or general dependency graph resolution.

### Composite metadata timestamp bounds (production direct)

The native-verified production include
`src/planner/operations/composite/metadata_stage/condition.rs` at C's
fixed commit `abf16110d2fc1779acc25438fa2ec905a0f340cfdbd57591c4f7d9f1a9d98fb3`
SHA-256 `eea72ae84858491bf3f6b8aaae1c4d16a43a354ab5693dcd0c1460825b19cd08`
is directly included by [the new harness](composite_metadata.rs),
SHA-256 `aa614624a698c7196498a979c479f6e112eb47b8353754271f3157894435e749`.
Its native source independently passed 601/601 with 13 documented
skips and Clippy, and actual fixed source/native 240 + 34 + 19 decisions.
The exact official Rust1.101 standalone compile/test exercised both
production and independent concrete tests, 2/2 success.

Kani0.69.0/CBMC6.11.0 using the SHA-checked official archive and exact
pinned beta compiler, `composite_metadata_timestamp` unwind2,
**0/8 failed**, success rc0, solver0.21108663s. Over arbitrary full-width
u64 now/ts, a valid timestamp is strictly later than the millennium
and no later than now or strictly below the next-day upper boundary,
with independent widened arithmetic. The lower and representable
upper equality boundaries are excluded, while u64::MAX after
millennium at the maximum clock remains valid without overflow.
This is an arithmetic/predicate claim only, not proof of release
provenance, metadata completeness, timestamp authenticity, or repository
execution.

[Exact successful console](evidence/composite-metadata-timestamp.log.gz)
is deterministic gzip of the original log bytes, decompressed SHA-256
`d50f71c8db1323cc1d936c2778072b6e0169c75c90f101ae64fae0f04e7ea6db`.
The first local wrapper invocation omitted the explicit already-pinned
archive environment and was stopped before the actual solver; no result
is claimed from that setup attempt. The independent bounded four-row
first-maximum/fallback check has concrete tests but was not attempted
symbolically in this short slot; `composite_metadata_bounded_fold`
remains unregistered and unproved. The new CI list includes only
the independently successful timestamp harness, and retry replay
includes the concrete tests. The existing production feature source
above is required at composition and is not duplicated by this proof.

### Exact composite release metadata freshness and filter precedence

The fixed, independently native-checked C production source
`src/planner/operations/composite/release_metadata/condition.rs` at
`c92eb012012ab6674df7af3c04cec870d5e3b37f22b9909bb5f3f1b7b7e7a791`,
SHA-256 `5b41ad167d2d4fb0ecc519fc200f471b6b5c3739a8091aac6167a83f8d4b2e76`,
is directly included by [composite release metadata harness](composite_release_metadata.rs),
SHA-256 `1bb56757defa5f51eff7cc2d3d95e74643b53f104e699a5262a51c4c5fc98f21`.
C's independent native evidence was 604/604 +13 documented skips,
Clippy, and exact actual pinned 247/428/35+1/87/28 plus old six-scope
controls. Official Rust1.101 direct standalone ran 3/3, including
65,536 filter flag/full-width combinations and concrete 0..2-row rank
selection and timestamp boundary checks.

Official SHA-checked Kani0.69.0/CBMC6.11.0 actual successful harnesses:

- `composite_release_metadata_freshness`, unwind2: **0/56 failed**,
  0.22838907s. All u64 now, observation and maximum: future observation
  returns no freshness, successful subtraction exact versus widened
  arithmetic, equality to allowed age fresh, no overflow at max.
- `composite_release_metadata_filter`, unwind8: **0/99 failed**
  (one unreachable), 1.3385403s. All input booleans and full-width u64
  majors and maximum increment: independent ranked rejection predicates
  for current/older, deprecated-from-clean-current, positive major
  excess, applicable above-latest, unstable; admitted iff none rejects.
  Major excess uses independent widened arithmetic; unstable relies
  on observed current/stability and same-scope policy flags. Rank and
  policy inputs are supplied by the checked caller, not independently
  proven release provenance, dependency graph or ability to edit.

`composite_release_metadata_two_rows` was reached but did **not**
complete before outer36s timeout (wrapper rc124). It remains unregistered
and unproved; bounded concrete checks are separate. This is not a
successful embedded current-selection theorem or a whole planner proof.
The same combined raw console additionally contains two actual successful
Julia pure **extraction-candidate** results, which belong to separately
prepared source commit and are neither part of this C claim nor a
mandatory CI registration until the production extraction is independently
native-tested and integrated. No proof result is inferred from timeout.

[Exact combined console](evidence/composite-release-julia-kani.log.gz)
retains original bytes, decompressed SHA-256
`06392e7af50a522e62ce1ebbc72e6bc3652db0f79a3de7306d3c91fb652fb099`.
Register only the two successful fixed C harnesses and concrete replay;
CI action pins unchanged. Production feature source is an earlier
required integration input, not duplicated here.

### Same-operator npm range batch independent algebraic model

The measured exact source candidate b5e8b2ee uses the canonical same
exact/caret/tilde operator predicate over stable numeric3 old/new labels
and the existing exact matched span, uniqueness and whole-manifest scope
checks. [npm_range_batch.smt2](npm_range_batch.smt2) SHA-256
`619715fb640a9e53d3196e6a53b703f0553b6990e8d0d5fbb6b362e1f9505755`
models the independent algebraic consequences of these **external
validated premises**, not the Rust parser, release provenance, or an
artifact/authorization path. It checks same operator whole-span emission
versus sequential preserved-prefix numeric suffix emission, arbitrary
factored outside bytes retained, two nonoverlapping factored spans
commuting for either order, signed offset shifts preserving gaps and
final bounds, and excluded scope/stale/duplicate/observer cases.
Satisfiable controls exercise exact/caret/tilde, changed prefix producing
different output, missing scope/identity, and both growing/shrinking
span coordinates. The actual locator, canonical u64 numeric parsing,
UTF-8/JSON grammar, exact matched bytes, and all non-overlap/identity
checks remain separate production boundaries and tests. No complete
program theorem is inferred.

The fixed final model independently ran actual local Z3 5.5.0 and the
Verus-bundled Z3 4.16.0: **10 UNSAT proof obligations, 9 SAT controls**
per solver, rc0. An initial model syntax typo was corrected before the
recorded successful result. A separate local run then obtained the
[pinned official PyPI 4.8.12.0 distribution](https://pypi.org/project/z3-solver/4.8.12.0/),
Linux x86_64 wheel SHA-256
`ffdbb89bc30befcef9b5cfb118d690b452320dccd44a6ae2f7b81caa369de042`,
and extracted only its declared Z3 ELF (no installation or build
lifecycle). That executable SHA-256
`5e07d54b632292a7bcc8528a82903323f7d74bd98844dea459ecaaebc4291b3a`
reported Z3 4.8.12, ran the same fixed model, and returned the exact
ordered 10 UNSAT and 9 SAT results, rc0. This verifies the older **same
solver version**, not the separate distribution-specific hosted
installation. The model is now registered in `models.sh`. Actual
complete runners on Z3 4.8.12 and 5.5.0 passed all **27 models,
370 obligations and 209 controls**, with byte-identical output SHA-256
`ee050070fa5a08ef8a204b3b0cfe1ed12ca11998abaaf2514158ccae22b14bd0`
(individual local runner wall times 6.727s and 16.939s, respectively;
not a performance comparison). The hosted exact-tree mandatory run is
independent and not represented as having passed by this local result.
Concrete production batch verification remains 642/642 +13 documented
skips and Clippy exact, and paired 32/128/512 output-identical
measurements are recorded separately.

### Verus arbitrary-set immutable memo and reviewed-stage finite progress

The same pinned official Verus release `0.2026.12.27.fb52791` /
Rust1.100.1 previously verified the 14-method executable specification.
Three independent mathematical memo theorems are now added for arbitrary
exact identities in the one immutable snapshot model: membership-based
cached decision equals uncached admission under the cache-subset
invariant; a new call starts empty even for changing snapshots; the
root-only guard does not extend cached permission to a different scope.
Separately, three arbitrary finite-set reviewed raw-stage theorems
establish row insertion only for an expected unseen identity and valid
header, subset and monotonicity invariant, repeated identity rejection
and other-member preservation; accepted insertion increases cardinality
exactly one, rejected row leaves cardinality unchanged, and the seen
set's size is bounded by expected; final exact equality transfers only
the selected set membership. The pinned Verus Set model is finite by
definition and the explicit vstd `lemma_len_subset` establishes the
cardinality upper bound. Production extraction, Rust BTreeMap identity,
raw header/parser, actual Git bytes/OIDs/CAS, cryptographic verification,
I/O, concurrency and authorization are separate trusted inputs or
production-test obligations, not conclusions of these abstract proofs.

The independent memo source temporary SHA-256
`92bfa56475d06ee2d94fdf9ebbce81a6273856d63d9558be2bf572f401b42a4f`
actually verified17/0; the corrected stage-only source SHA-256
`4f69bde0e723fc55493f3bbdc358c5805797839339c79681e15fd2a90e4fb603`
actually verified4/0 including its own main. The first attempt using a
filename with a dot was rejected before verification, and an earlier
stage draft had one unproved subset-cardinality postcondition; these
failed attempts were not counted. Renaming the identical memo bytes
and explicitly using the proved vstd set length lemma (removing redundant
deprecated finite premises) resolved both. Exact final combined
[verus_logic.rs](verus_logic.rs) SHA-256
`93c34f2ce548cc5591f6b8c251e986a8df81059fa3436412448ef8b64090e0cb`
is the actual rerun combined source with existing main once, **20
verified / 0 errors, rc0 in 1.782s**. This is a demonstrated combined
count, not adding standalone counts 17+4 and double counting main.
The existing CI wrapper expectation changes14→20 only because the
exact combined source locally produced that success. No reduction of
old obligations, and hosted rerun still needs its own exact result.

Original local success console bytes are preserved as deterministic
gzip: [combined](evidence/verus-memo-stage-combined.log.gz) decompressed
SHA-256 `226338aece202809cbe84d088bcc294bffe93ca25e43f9f9deac395eef49b93e`,
[memo](evidence/verus-memo-stage-memo.log.gz) SHA-256
`38e4c7c3d8ba66dff599f18fd71e8d9a61e4a9d5f0f4968e6b8cc4dc26e2df87`,
[stage](evidence/verus-memo-stage-stage.log.gz) SHA-256
`a32296e39073276952714a3e294ebce6bf5773133856e075abfab0af05d53ae0`.
Earlier non-success log hashes retained separately locally (memo
58b62870b8ef5715f4d3463813b2d9d05c56d08465e9187b1aeace78028e7930;
stage56569243f0d5520b553f3a36d31a5b8409c39423ea4358a91b98f953520f0e0a).

### Direct package-manager pending alternative and peer/engine singleton current

Fixed independently native-verified C production files included directly:

| Production source / final source evidence | SHA-256 |
|---|---|
| `composite/release_metadata/package_manager/selection.rs`, fixed source cd8f602… / docs `889aa03859067c7a626335fdfeb3659e7cde11d6e068033ad48158783b81eda2` | `d0a917c367f2711d0f742ab7297c6c7950819e4ce491d6dbf5dd2e0b95769a0e` |
| `composite/release_metadata/peer_engine/current.rs`, fixed `946cb935c48301d621de8155eeb217cf06c4753f9a61dbea80d89bcb701e54eb` | `f84a608827770bd4a8cd2269ea26948bc38ef03c4f09ba06efd81e3c404b45e1` |
| [PM selection harness](composite_package_manager_selection.rs) | `dbdeb7237a5385af1b60817077cfead98fa9396890040e93cdf9a0d0106ab8cf` |
| [Peer current harness](composite_peer_engine_current.rs) | `a7de8e597237495cdb95931676014f17e82541d445f9552eab6acfa9d7c0e247` |

PM actual independent native 605/605 +13 documented skips and Clippy,
fixed source/native19 /28 proposed /28 negative decisions exact.
Peer/engine independent native606/606 +13/Clippy, actual source/native
43/50/5 engine/5 invalid/33 controls exact. Official Rust1.101 direct
standalone2/2 PM and2/2 peer current, including exhaustive small
pending flags, full-width index controls and one/two-row boundary
rank checks; separate release bounded-current standalone3/3 also
succeeded. These concrete tests do not establish symbolic results for
any unexecuted or timeout harnesses.

Pinned official SHA-checked Kani0.69.0/CBMC6.11.0 actual successes:

- `composite_package_manager_pending_alternative`, unwind2,
  **0/5 failed**, solver0.15261881s: arbitrary full-width selected/index
  usize and boolean flags; true only if a ready winner exists, a
  pending candidate index is strictly greater than the selected index.
  Positive distance cannot overflow; the predicate does not establish
  source selection or any executable update authority.
- `composite_peer_engine_single_no_lock`, unwind4,
  **0/381 failed** (six unreachable), solver3.2341807s: actual generic
  source instantiated with arbitrary u64 rank and optional cap, any
  matches/deprecation flags, one row and both Min/Max choices. A lone
  matching release wins before cap; absent range match produces no
  current. No installed or sibling fallback is synthesized. Arbitrary
  many-row selection, parsed versions/ranges and provenance remain
  outside this proof.

The combined wrapper reached `composite_release_metadata_current_single_fullwidth`
then exited124 under its outer32s limit; no proof result for that
harness. PM selection of up to four flags, peer/engine two bounded
ranks and prior release metadata bounded u8 two-row harnesses were
not reached. They remain unregistered/unproved. The new CI names
register only the two independently completed successes and concrete
replay (unchanged action pins). Fixed C native production sources are
required integration inputs, not duplicated here.
[Exact combined console](evidence/composite-pm-peer-current-kani.log.gz)
is deterministic gzip of original bytes, decompressed SHA-256
`c2ed07573cb24e6bb379f5fe61e303567158cceb8c789263aa2193a91a203f1d`.
### Arbitrary-length mathematical highest-ready bucket selection

The reviewed current production pure package-manager selector uses
`rposition(!pending)` with last-pending fallback for a finite input,
where index order is supplied by the already sorted/version-ranked
caller. The standalone abstract Verus sequence specification adds
well-founded recursive `bucket_choose`, two possible winner
characterizations, proof that a nonempty sequence selects its unique
highest ready member (or final pending member iff all are pending),
empty selection iff no members, uniqueness of both index and pending
flag, and proof any strictly later member after a ready winner must
be pending. All-pending fallback is necessarily the last index, hence
has no later alternate. This is an arbitrary-length
**mathematical specification**, not a proof the Rust iterator
implementation, upstream rank, semver parsing, runtime or service
authority conforms.

The same fixed official Verus release 0.2026.12.27.fb52791 with Rust
1.100.1 and one solver thread actually ran the exact **combined**
source `verus_logic.rs`, SHA-256
`01d46b315668f2e9ee7d5dc84989b6b46bc3fde28a272d5dce2ae32c7dadb618`,
and reported **24 verified, 0 errors**, rc0, 2.947s.
This includes the previous 20 plus the recursive termination
check and three proof methods; no independent duplicate counts.
The mandatory wrapper is updated to exact 24 only after that real
combined PASS. [Selected actual solver evidence](../docs/recovery-evidence/verus-bucket-choice-24.json).
Production Kani and concrete source comparison are separately scoped;
this mathematical result alone does not imply unbounded production
coverage.


### Direct package-manager selector: every symbolic flag pattern through four

The earlier variable-length prefix proof was not reached under its
combined timeout. The separate fixed-length harness
[composite_current_small.rs](composite_current_small.rs) SHA-256
`e7936263fca1e430e54ee16e10cfed5d5394f75878319f93ef0bc19865bb7b5b`
instantiates one arbitrary `[bool; 4]` (no assumption/guard on the
symbols) and calls the actual production selection independently for
every prefix of lengths 0,1,2,3,4. Each is checked against explicit
highest ready or all-pending fallback expectations. Production
selection module SHA
`d0a917c367f2711d0f742ab7297c6c7950819e4ce491d6dbf5dd2e0b95769a0e`,
independently fixed C source cd8f602 and prior exact native/Clippy
evidence above. The same harness file includes references to the
unchanged release current and peer current production modules;
their hashes are also recorded in the raw output and wrapper.

Pinned official Kani0.69.0/CBMC6.11.0 and compiler
1.102.0-beta.1 (0330530c0 2026-12-21), exact archive checked,
`pm_select_fixed_four_prefixes`, unwind6, **0/402 failed**
(seven unreachable), solver4.694165s, rc0, one harness verified.
The selected named CI proof is now mandatory using the full exact
harness source. The other separately named release/peer current
draft harnesses in that file were **not executed in this run** and
are not registered. Their prior timeout or unreached status remains
unproved; the extra concrete test is also not claimed here. Kani
reports warnings about constructs which would fail if reachable;
the actual selected harness completed successfully with unwinding
assertions intact. [Exact solver log](evidence/composite-pm-fixed-four-kani.log.gz)
preserves all output, decompressed SHA-256
`7a9f74452576f73219dd67c3cb3b4fc760b9a70c540abb7a1072fe89e7cbc8db`.

This is bounded direct production selection through length4 with all
Boolean patterns, not arbitrary-length actual iterator verification.
Separate mathematical Verus sequence/unique-winner results and
full-width alternate predicate are distinct, and neither implies any
authorization or release approval.
### Independent ordinary branch membership and pending pruning

The independently native-verified C fixed source
`756d91c1b1cde8eaefa9315a7f44fdfc4c0db70bd0d4f3f7eaeb59c884f37ea8`
has the exact pure
`src/planner/operations/composite/ordinary_source_branch/membership.rs`
SHA-256
`4f08ddacbdb942566cdcfb6b6ac87ed759412457424459e32337af5086932268`.
Its actual separate native gates were 608/608 +13 documented skips,
Clippy, fixed source/native166/68/153 decision/membership counts
+7 pin collisions +6 pending cases +15 negative controls, no
observed differences.

[ordinary_membership.smt2](ordinary_membership.smt2), SHA-256
`271a87a020409456860e5cd0d77b9ef6573c8b07ff8a860605435e56e07ada69`,
models the independent canonical identity first-seen map, preserving
prior first indices and other keys, keeping exactly novel entries,
a partition of supported first declaration collision versus held
unsupported collision, unsupported or inconsistent group/slug
making completeness false, and ready/pending retention based only on
the previously kept membership set. If all kept rows are pending,
all survive; if a ready row exists, no pending row is retained.
The satisfiable controls distinguish supported/unsupported collision,
missing group consistency, all-pending/mixed membership and a
previously discarded row not influencing pending pruning.

Actual BTreeMap, key string equality, stable sorting, source
lookup/ranking, branch naming, lookup publication-age threshold
versus emitted `isBump` metadata, and Git/SCM authority are outside
the symbolic model. In particular emitted source age0 is not
evidence that the earlier lookup readiness threshold passed.
No direct Rust proof of this whole algorithm or unbounded concrete
execution is inferred.

### Independent Gregorian recurrence and UTC arithmetic decomposition

The previously tested Gradle production calendar remains unchanged
(SHA `453de170036fb76de53e175fa34e0bbad1da8a572e37275d27d97407d4a09017`).
The direct Kani safety harness passed; the direct complete/partitioned
semantic-equivalence targets previously timed out and **remain
unproved**. Separate concrete exact midnight enumeration of
2,987,160 date triples found 2,932,897 valid dates contiguous from
epoch and checked independent arithmetic, plus 69,120 clock/offset
boundary cases (documented above).

The newly registered independent
[calendar_arithmetic.smt2](calendar_arithmetic.smt2), SHA-256
`0cd24d2fdbb264304fda4b2286c85b482c41c2e0021115f3382dc5ebd7bc85ac`,
contains separately scoped mathematical exact Euclidean quotient/
remainder carry checks for divisors4/100/400, their 400-year shifts,
nested Gregorian divisibility, the inclusion/exclusion annual and
400-year counts, month prefix/length recurrence, date adjacency and
ordinal within year, and exact signed local/offset arithmetic and
u64 representability under the external bounded nonnegative day
index premise 0..2,932,896 from the separately concrete-enumerated
accepted date domain. It includes explicit leap/nonleap, century
carry, February validity, Unix underflow/zero and largest date
offset witness checks. Each step's arithmetic premises are stated;
no Rust parser, direct slice iteration, checked operation semantics
or full symbolic production conversion claim.

Two preceding independent *coupled* model attempts were not
registered: direct div/mod at each three-second cap reached no
query result (both exit124), and globally coupled exact Euclidean
linear constraints completed only the first three UNSAT checks
then both exited124. The final independent partitioned mathematical
model then completed all **19 UNSAT and 9 SAT** checks on both
Z3 versions, rc0. The original attempted source bytes and actual
partial results are preserved in the evidence; the final split
does not retroactively prove the timed-out direct Kani conversion.

### Actual combined independent model runner

Both exact registered new models independently ran on fixed
Z3 4.8.12 and 5.5.0. Ordinary **11 UNSAT/7 SAT** and calendar
**19 UNSAT/9 SAT**, in the exact ordered control/proof convention.
The **whole** registered runner now succeeded on both versions
with 29 models, **400 proof obligations and 225 satisfiable
controls**, rc0, byte-identical output SHA
`c128b03b1227d3a9c170daffbfe8241839685a015b376134db4d93d9b9a8e12b`.
Local observed runner times 6.631/15.318s are not a comparative
solver performance claim. [Exact selected evidence and incomplete
attempts](evidence/ordinary-calendar-models.json).
Neither result is a hosted CI pass on a newer source SHA, nor a
complete program-wide formal proof.


### Ordinary direct pending predicate and concrete two-member membership

C final native-fixed ordinary source
`756d91c1b1cde8eaefa9315a7f44fdfc4c0db70bd0d4f3f7eaeb59c884f37ea8`
has exact production membership SHA
`4f08ddacbdb942566cdcfb6b6ac87ed759412457424459e32337af5086932268`.
The [source-direct harness](ordinary_membership_conditions.rs) exact
bytes SHA
`b505f9011b26b2698c2fb143611bb5a721167e4451ce9aaa90c3ac4b163d559f`
were included against that unchanged source (local run filename had
the draft suffix; identical file bytes now stored under descriptive
registered name).

Actual official Rust 1.101.0 standalone executed **2/2 tests**,
including the production first-pin-collision fixture and all
2,048 assignments of eleven Boolean flags to a two-member fixed
canonical-value/string-label roster. Cases cover same/different
keys, supported first dev-pin vs later patch/minor precedence,
changed/same declared value, absent/different common group and
slug, pending pruning after first-entry collision elimination
and after completeness review. This is exhaustive only within that
two-member fixed-label finite Boolean fixture, not arbitrary
strings, counts, BTreeMap, sort behavior, or branch identity.

Pinned official Kani0.69.0 / CBMC6.11.0 actual
`ordinary_pending_member_boolean` unwind2 **0 of 3 failed**,
one verified harness, rc0, arbitrary two booleans, directly
proves the production pending membership predicate. The separate
more ambitious `ordinary_membership_two_fixed_labels` reached
compilation then exceeded the 10s wall bound, exit124, no verified
result, unregistered. The wrapper's outer successful completion
is **not** a second harness pass; individual statuses in raw log
are authoritative. CI now mandates only the first Kani name and
the actual concrete truth table; no action pin or source change.

[Concrete actual log](evidence/ordinary-membership-concrete.log.gz)
decompressed SHA
`032da9f52ec754690809a3fb1aa0d1350957d278eae473845c5dccbfbf27e612` and
[combined actual symbolic attempt](evidence/ordinary-membership-kani.log.gz)
decompressed SHA
`dd29edebd07c9526d59e3f2ad0741b2bb0f79cafe32778e7a96668cc633fb664`
preserve all exact output. Independent ordinary-membership
mathematical model, native source fixtures, lookup/emitted age
distinction and SCM/authority are separate; these results are not
complete actual program-wide proofs.

### Direct literal-preview span bounds and finite UTF-8 reconstruction

Actual independently native-fixed C literal preview source eee9888
and final evidence commit
`77c3a35f7044b892746742a249c57e9eb564f36649a0f3482624482702b089d0`
passed 611 Rust tests +13 documented skips, Clippy, source/native
68 previews and153 literal edits,20 exact original-byte comparisons
and4 negative controls, no observed differences. Exact production
`src/providers/npm_literal_preview/splice.rs` SHA-256
`8d0c17db2c4a53a5a2d5abe8d1122da79960f36bb9ec7b06aa1bbe551d766a45`.
The directly included [harness](npm_literal_spans.rs), identical
tested bytes under the local draft filename, SHA
`e4272908db6a05a7ed7520b9158562d9a046199ba725f86c3b4d9e6d100e3577`.

Actual pinned Kani0.69.0/CBMC6.11.0
`npm_literal_splice_checked_span_bounds`, unwind2, arbitrary
full-width usize offset/start/end/len, **0/55 failed**, rc0,
solver2.4017947s. The source predicate is equivalent to successful
nonnegative checked differences with strict nonempty width; when
accepted, each segment's checked addition recovers the exact
boundary and partition sum. This is a direct source proof of span
arithmetic, not UTF-8 parsing or arbitrary reconstruction.

Official Rust standalone actual **2/2** includes the source
regression and all 14,641 ordered/unordered two-span endpoint
assignments in one fixed nine-byte UTF-8 text, including invalid
out-of-range and split-codepoint endpoints, against independent
byte-slice reconstruction that also validates every segment.
The same test exercises81 extreme usize boundary tuples. This is
exhaustive only for that concrete finite string and range roster,
not arbitrary-length string parsing, source literal provenance,
AST/registry eligibility or write/publication authority. CI now
runs the successful named Kani proof and finite concrete replay.

[Exact Kani log](evidence/npm-literal-spans-kani.log.gz) SHA
`8ec320164a51c5ccd155b08f018875a3739f1aa1710c78abfb139eae8ceeb4a5`
and [concrete log](evidence/npm-literal-spans-concrete.log.gz) SHA
`a5d350acc0dd88d949c23d4373f088766c6c3a00209acf93d1502149d7125a9f`
are original decompressed bytes. No unexecuted Gradle clock/offset
target claimed.
### Independent reviewed uv HTTPS versus local artifact roster model

Exact E native-fixed `1d5e99fd0592960a7abcd6314dfcbcb7275c74941f338e1a8dc2427e1ea9323f`
passed588 Rust +13 documented skips, Clippy, actual private local and
HTTPS reviewed pairs. Actual local pair supplied six independent
receipt hashes and zero lock hash bindings; HTTPS pair bound all
six lock hashes and zero sizes. Each had four explicit held controls.
The fixed production module hashes are:

- `src/lockfile/uv/https_pair.rs`:
  `d0879e54f8c4e38e8b271f45cd5e9a0e1fdd91bd57cbd89e97074e991f4af1bb`
- `src/lockfile/uv/local_pair.rs`:
  `46a60f079bc87bd4491fdfd91602b37093012a3ec85792ff76b2e463006a637b`
- `src/lockfile/uv/pair_common.rs`:
  `f0e0b06bbff63f102449160b30e4dfd1d37b777a46a21ce416a6502ad8287891`

The independent [uv roster model](uv_pair_roster.smt2) SHA
`2c49cb1279acdab73b174f0fae593791bf22086d7c18105bc523134d350aacc5`
models exact three-way filename/digest membership, independently
checked receipt flag, destructive consumption, unique global digest
use, exact full roster with no remaining supplied or index rows,
and ordered old/new tag identity rather than mere set membership.
Local receipt validation does not imply lock hash binding; neither
format implies sizes, runtime/source/artifact legitimacy or
publication authority. Count and canonical filename mapping are
externally validated premises, not proofs of BTreeMap, SHA, wheel
archive metadata, actual HTTPS or TOML parser/byte reconstruction.
Both fixed Z3 versions actually returned **12 UNSAT /8 SAT**, rc0.

### Independent urgent Node known lock owner and raw qualification

Exact production `1a8441e2420c9300f6831faf98da997ec1ff3fb440c397d78c7e80f18881c3e4`
and final evidence `aa28579b5d198b8ddf95532a82017f36eaeee4a069d0c2e5525bdb4dbdd86f04`
fixed the generic pending manifest-only stage/recovery contract.
Native actual 769/769 +14 documented skips, Clippy, eight independently
matched checks, and six same-directory/shared-root invalid
deletion/link/mode-only held controls. Exact production
`src/workspace.rs` SHA
`c0398f206e9b36d547697137b36cb2b6c026b9c665b27ea2cb22d0fccf8eec16`,
`src/git.rs` SHA
`5059b43e5860245ec22b7e22ad5f1e222c33e6aa83a3b5a4c1aa573988b804d8`.

The independent [Node owner model](node_stage_owner.smt2) SHA
`678abbfcef31af4295cbe7697e206ef24e6212073dfd161a54b925284a05bb5d`
represents exact committed known-owner path and actual changed
identity coverage as a conjunction with prior gates. An unrelated
changed lock cannot cover the expected owner; all known owners
must be covered. The mathematical generic stage model separately
includes the prior global raw regular-modification/path checks.
The recovery model separately requires qualifying actual changed
Node rows in the same pairing directory or exact root-lock,
all-root-scope, nonempty-manifest shared transaction. Qualified
recovery headers require M, same regular mode and distinct Git blob
identity. This matches the newly added specific qualification and
does not claim generic recovery gained global path validation;
unrelated non-Node rows lie outside the new qualifier. Withdrawal
is an independent prior contract. Actual canonical path ownership,
same-directory/root classification, genuine Git raw metadata/
object identity, receipt and lock graph semantics and any
authorization are external. This is not direct source proof of
the Git parser or branch/ref operations, and no lock authenticity
is inferred from path coverage.

An initial final-model run on old Z3 timed out at three seconds
after13 UNSAT and seven SAT controls; the new solver completed
13/10. The subsequent exact source uses constructive finite
witness arrays only for the three remaining SAT controls
(no proof changes), and both fixed solvers returned **13 UNSAT,
10 SAT**, rc0. The incomplete attempted source/output are
preserved; their partial successes are not counted again.

### Actual 31-model runner, independently retried without duplicate work

The final exact registry contains 31 models. The first combined
bounded run on Z3 4.8.12 completed all31 in7.255s; on 5.5.0
the overall26s deadline expired before any runner line was emitted,
exit124. The registry was reverted to29 pending independent
successful evidence, with the old actual result retained. A new
separate run of identical source/registry on 5.5.0 then completed
all31 in15.087s, rc0, with byte-identical output to the old run:
**425 proof obligations, 243 satisfiable controls**, output
SHA `7eb74c24f37cce243cd91bb3447145d1f07382b4b2b4e179ba652b76722565f5`.
Only now are both models registered. Actual local solver timing
is not a performance comparison, and no newer hosted exact gate,
direct source proof or complete program correctness is inferred.
[Exact raw runner lines and incomplete attempts](evidence/uv-node-owner-models.json).

### Independent generic npm lock-only hold and typed single-lock scope

E exact native-fixed
`724fdc66e0c7808db267db2d5410646777d421930136a06a54922e5452da303c`
and final evidence
`2f9230e42d6265b724030e3ad1b27795e9c92b32fefe33bffd996e2a5cd9783e`
passed759 Rust+14 documented skips and Clippy. Actual fixed private
npm old/new pair2 and retained1, typed local SHA-1/SHA-256 both
passing, generic stage/restore holds4 and wrong receipts6. Fixed
`src/lockfile/npm.rs` SHA
`dacfca86b5cb3b09e90999d24f73ee479201b71e7145fd7b171a59f6a858d62e`, `src/git.rs` SHA
`b25885e674f2149bb18471a2ec32b23da843490200693ec6607aa95bea70548f`,
`src/git/reviewed_stage.rs` SHA
`eb9156187207b67005fb611f992063876de27993a91358920b9aacd5b05771fb0a`,
and roster SHA
`eae582087af2490549465072b44cbb5908379a9c5b05771fb0a7baa16a47f56f`.

The independent [npm stage mathematical model](npm_lock_only_stage.smt2)
SHA `3f85b42442b01fa30b65ae43f3beb4bd3ab4964ea8bfc15253055b6407494376`
separates the ordinary generic changed-lock gate (a canonical
same-directory changed manifest or exact shared root scope is
required, in addition to prior raw/reference checks) from the
explicit reviewed standalone one-lock candidate. The mathematical
typed path requires exact closed original manifest/lock inputs,
reviewed receipt and identity, unchanged candidate manifest,
one exact changed lock key and regular modification. Even an
accepted typed receipt cannot create generic lock-only approval.
Canonical ownership and exact original/candidate bytes, genuine
Git metadata/object identity, actual cryptographic receipt checks,
semver/graph/solver operations and publication authority are
external predicates, not direct verified Rust/SCM properties.
This model complements, rather than replaces, the existing npm
lock-only graph and reviewed-stage exact roster evidence.
Both fixed Z3 versions returned **7 UNSAT/7 SAT**, rc0.

### Independent joint finite source membership model

C's exact source/native-fixed
`cc8af7ce8dc3fe397e4e575da93215544d8655990c7f25e333600ee6124a6983`
and final evidence
`6715e70a995ddb1aa8b83065f2fb05fa9d73d8af82af9607ab8c9141e7cd4537`
passed655 Rust +13 documented skips, Clippy/fmt and ten actual
source/native scenario counts 221/103/195/26/120/16 exact.
The actual source context uses selected supplied original files,
not the complete original repository.
`src/planner/operations/composite/joint_source/model.rs` SHA
`38d4eb2854d3997393f503592135f5984ff29dfaced65160ec6d1059fe66ee3e`
remained byte-identical through source inventory corrections.

The independent [joint mathematical model](joint_membership.smt2)
SHA `4d1fc1cd18ff051493af7ce5d128520c3dd9d3b099b413176994bb2fe580f1b3`
represents immutable first-lane review and supported same-lane
ordinary-pin versus action-digest collision shapes. Unknown
or cross-lane membership cannot restore complete status after
pruning. Given a nonempty kept set witness from the actual
first-identity map, the independent membership theorem proves
a nonempty set survives: all pending retains all, otherwise a
ready witness is retained and pending members excluded.
This is a mathematical nonempty-set argument, **not** a direct
proof of actual `Vec` index safety, BTreeMap identity or arbitrary
string/serde ordering. Position absence and final group
completeness remain distinct checks; singleton Node runtime
projection requires a finite complete member scope. Automatic
intent does not create merge/executable authority. Exact
branch grouping, first identity and upstream ranks remain
externally validated premises. Actual C native/original gate
scope and earlier direct pending-member proofs are separate.
Both fixed Z3 versions returned **11 UNSAT/8 SAT**, rc0.

### Actual combined 33-model verification

The entire registered runner now actually succeeded independently
on Z3 4.8.12 and5.5.0, rc0, output byte-identical:
33 independent mathematical models, **443 proof obligations and
258 satisfiable controls**, SHA
`564bee3501b606df4f50a2892c57125c6282e37b8576ae10e3bcc321aab10081`.
Local observed times4.779/13.945s are not a performance comparison.
[Exact selected output and model identities](evidence/npm-lock-only-joint-models.json).
No direct all-program, newer hosted gate or deployment claim.
