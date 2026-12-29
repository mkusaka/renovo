# Budget proof target

**Status: unverified.** Kani was unavailable in the implementation environment. The standalone harness imports the production scheduler with a relative module path and stays outside the normal Cargo test targets. Unit test success does not imply proof success.

With the Kani Rust verifier installed and its toolchain initialized, run from the repository root:

```sh
kani verification/kani.rs --harness permit_restoration
```

The target selects a nonzero 64-bit capacity and up to two arbitrary 16-bit reservation sizes. Zero sizes cannot form a reservation. Assertions cover rejection of oversized jobs, deferred dispatch when capacity is occupied, cancellation of pending work, both sequential permit drop orders, and final restoration of the full budget. The unwind bound is eight. Any unwinding failure, unsupported library operation or incomplete run leaves this target unverified.

This model has one dispatcher, no concurrent interleavings, and at most two live permits. It does not cover process crashes, leaked permits, OS resource enforcement, or whether estimated bytes match a worker's actual memory use. Record the verifier version, source revision and complete result before marking the target verified.

## Bounded concurrency and mutation checks

The following checks use the normal Rust compiler, Python 3 and mold. They do
not require Kani or extra crate dependencies. Run from the repository root.

```sh
RUSTFLAGS="-C link-arg=-fuse-ld=mold" cargo nextest run --locked --test scheduler_interleavings --test fuzz_smoke
python3 scripts/mutate_budget.py
```

The scheduler test enumerates 60 operation orders. Two workers release
reservations, the dispatcher cancels one pending job, and the dispatcher polls
twice. A separate FIFO model checks every step. A second test starts two
worker releases and one independent admission at a common barrier for 16 rounds.
The barrier test samples real concurrency. These checks do not enumerate
individual atomic instruction orderings or weak memory behaviors.

The mutation campaign compiles one unchanged scheduler and six isolated variants
in a temporary directory and runs each variant's production unit tests separately.
The variants change capacity comparisons, FIFO insertion, cancellation, debit
and refund accounting. The command fails on a stale replacement, compilation
error, timeout, failing baseline, missing tests, or surviving variant. Results
apply only to these six changes. There is no repository-wide mutation score.

The manifest smoke test shares the libFuzzer callback in
`fuzz/manifest_input.rs`. It checks five synthetic seeds and all single-byte
deletions, prefix truncations and six byte substitutions per offset. See
[the fuzzing instructions](../fuzz/README.md) for coverage-guided runs.
