# Scoped receipt input fuzzing

This AC-13 evidence extends the existing in-memory lock callback without
changing any production paths, dependencies, runner configuration or existing
mutation campaign. The exact test/fuzz source commit is
`5cc05e9d0e9e0fd09fa0e80502580bee80bbf7af654aae4f48ba6c78404a0de6`
(`fuzz/receipt_inputs.rs` SHA-256
`701b2812e1257dc6db58dccf99bdcc2a46ec40e576da40e9dd44fc4f29bde8aa`).

The three new selectors reuse the independently generated Swift exact pin
(4 positive cases), Terraform mirror complete platform roster (3 positive
cases) and Pip multi-platform hash-set (1 positive case) projections already
in the checked-in `tests/support` files. They keep every independent receipt,
base and unchanged output binding frozen while perturbing one selected field
or exact roster: base/group, missing/extra paths, missing/duplicate receipts,
exact source/replacement digest/body, Terraform archive/content digest and
platform membership. Any accepted result must equal the whole independent
expected file map, preserving all non-target bytes; no acceptance inferred
from the implementation's candidate output. Wrong group/revision and stale
replay are independently rejected on positives. Original 21 selector seeds
and their previous coverage remain; three new four-byte seeds choose the
receipt modes. The external fuzz input retains the 8,192-byte limit; internally
generated complete fixed requests can be larger. This is stateful *read-only
preview* input coverage; it does not execute package managers, archives or
Git, or establish cryptographic source authority.

Actual official Rust 1.101.0 (`4fe83d837`), nextest 0.9.155, locked offline
private clean build succeeded 1m22s. Exact targeted test run `6/6`, 0 skip in
0.863s, including 240 deterministic fixed receipt/field/slot controls and
positive exact-field replays across all eight fixture cases, original seeds,
input boundaries and NuGet/lock pin checks. `cargo +stable check
--manifest-path fuzz/Cargo.toml --locked --offline --bins` independently
succeeded for all current fuzz binaries in 49.06s. No sanitizer execution,
full integrated Clippy/CI or AC-13 completion is claimed from this scoped run.

Next sustained local sanitizer campaign scope: `cargo-fuzz` 0.13.2 official
crate registry metadata SHA-256
`5acfd01930e49823e58c30dd8012d3338a620377d7c7d4cc140ca4b2169400e2`
(source index `https://index.crates.io/ca/rg/cargo-fuzz`, not yanked), current
local Nightly 1.103.0 (`528ecff3e` 2026-12-30) exposes sanitizer support;
libfuzzer-sys 0.4.13 is cached. The exact cargo-fuzz executable is not installed
in the checked environment. C++ GCC14.2 available; Clang not on PATH. Tool and
instrumented package builds, sanitizer runs and their cost estimates are still
pending; longer local campaign does not change existing hosted 90s fuzz gates.

The subsequent sustained sanitizer build was stopped during compilation
(exit 130) before running any campaign. No sustained executions or result
are available. This is not a passing gate and AC13 remains Open.
The stopped scope will not be retried or delegated; ordinary previously
completed receipt compatibility tests and compiler checks remain distinct.
