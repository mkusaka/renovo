# Budget proof target

**Single-permit proof verified. Two-permit proof unverified.** The standalone harness imports the production scheduler with a relative module path and stays outside the normal Cargo test targets. Unit test success does not imply proof success.

For a manual Linux x86-64 CI run, start with Rustup, curl, GNU coreutils
and tar on an ephemeral runner. The script verifies the pinned archive
digest, installs its matching Rust toolchain in a private directory,
copies the two source inputs, prints their fingerprints and runs exactly
one harness. It limits verification to ten minutes and cleans its temporary
directory on exit. Do not expose deployment credentials to this job.

```sh
bash verification/kani.sh single_permit_restoration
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

The two decomposed harnesses remain unverified. Both use unwind 2. Each assumes two nonzero
16-bit requests with an arbitrary 64-bit capacity. The
`accepted_pair_restoration` case requires that both reservations fit at
once, then checks both possible release orders. The `pending_cancellation`
case requires that each request fits on its own while the sum exceeds
capacity. The second request must wait, then be removable without releasing
bytes held by the first.

The larger `permit_restoration` harness selects a nonzero 64-bit capacity and up to two arbitrary 16-bit reservation sizes. Zero sizes cannot form a reservation. Assertions cover rejection of oversized jobs, deferred dispatch when capacity is occupied, cancellation of pending work, both sequential permit drop orders, and final restoration of the full budget. The unwind bound is eight. Any unwinding failure, unsupported library operation or incomplete run leaves this target unverified.

This model has one dispatcher, no concurrent interleavings, and at most two live permits. It does not cover process crashes, leaked permits, OS resource enforcement, or whether estimated bytes match a worker's actual memory use. Record the verifier version, source revision and complete result before marking the target verified.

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
21,168 inputs across 24 nonzero capacities, 21 choices for each 16-bit
amount and both release orders. Inputs include zero, the maximum 16-bit
value and the maximum 64-bit capacity. This finite sample cannot establish
the symbolic result. It also runs the scheduler's existing unit tests.

```sh
mkdir -p target/verification
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/kani.rs -o target/verification/restoration
target/verification/restoration
```

## Bounded concurrency and mutation checks

The following checks use the normal Rust compiler, Python 3 and mold. They do
not require Kani or extra crate dependencies. Run from the repository root.

```sh
RUSTFLAGS="-C link-arg=-fuse-ld=mold" cargo nextest run --locked --test scheduler_interleavings --test fuzz_smoke
python3 -B scripts/mutate_budget.py
python3 -B scripts/mutate_dispatch.py
```

The scheduler test enumerates 60 operation orders. Two workers release
reservations, the dispatcher cancels one pending job, and the dispatcher polls
twice. A separate FIFO model checks every step. A second test starts two
worker releases and one independent admission at a common barrier for 16 rounds.
The barrier test samples real concurrency. These checks do not enumerate
individual atomic instruction orderings or weak memory behaviors.

Each campaign verifies its baseline first, compiles each mutation as a
separate module and runs its test set independently. A missing or ambiguous
source anchor, compile error, timeout, failed baseline, missing test result
or surviving mutation fails the command. No campaign edits production files.

- The budget campaign mutates 12 scheduler decisions covering queue length,
  FIFO order, admission limits, cancellation, debit and release accounting.
  It runs the scheduler's existing production unit tests against each variant.
- The dispatch campaign uses the checked-in Cargo.lock in an isolated copy
  of the crate and requires the dependencies to be cached locally. It builds
  offline, reusing the Cargo target directory. Eleven variants change schema
  checks, worker limits, empty-batch handling, manifest paths and identity,
  memory charging, or the 128-job boundary. The dedicated
  [preflight tests](dispatch_preflight.rs) use an injected callback and count
  invocations. A rejected request must not start a worker, including when
  the invalid job occurs late. The campaign never launches Podman.

The local baseline tests passed and all 12 scheduler and 11 dispatch
mutants were detected. These mutations are selected examples. They do not measure repository-wide
mutation coverage.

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
