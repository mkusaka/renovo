# Budget proof target

**Status: unverified.** Kani was unavailable in the implementation environment. The standalone harness imports the production scheduler with a relative module path and stays outside the normal Cargo test targets. Unit test success does not imply proof success.

With the Kani Rust verifier installed and its toolchain initialized, run from the repository root:

```sh
kani verification/kani.rs --harness permit_restoration
```

The target selects a nonzero 64-bit capacity and up to two arbitrary 16-bit reservation sizes. Zero sizes cannot form a reservation. Assertions cover rejection of oversized jobs, deferred dispatch when capacity is occupied, cancellation of pending work, both sequential permit drop orders, and final restoration of the full budget. The unwind bound is eight. Any unwinding failure, unsupported library operation or incomplete run leaves this target unverified.

This model has one dispatcher, no concurrent interleavings, and at most two live permits. It does not cover process crashes, leaked permits, OS resource enforcement, or whether estimated bytes match a worker's actual memory use. Record the verifier version, source revision and complete result before marking the target verified.
