# Implementation ledger

The release decision is **no-go**. Each row records a delivered slice and remaining acceptance work. A passing unit test only covers its stated boundary.

| Phase | Present | Remaining release gate |
|---|---|---|
| P0 | Rust 2024, unsafe forbidden, locked dependencies, pinned CI | Audit, coverage, target matrix |
| P1 | Pinned source inventory, snapshot comparison harness | Capture genuine reference runs and baseline |
| P2 | Typed updates and deterministic JSON report | Protocol negotiation, process cancellation |
| P3 | Scoped GET authorization with test transport | Broker, TLS gateway, registry auth, egress and redaction integration |
| P4 | Partitioning, FIFO budget and offline Podman smoke probe | Workspace isolation, actual resolver execution, cleanup tests |
| P5 | Strict JSON5 subset and ordered package rules | Presets, templates, migration and full matching parity |
| P6 | Pure provider interfaces and contracts | Stable external SDK, adapter feasibility |
| P7 | SemVer selection and grouping | Workspace graph, branch identity, scheduling parity |
| P8 | Manifest reconstruction and exact validation | Artifact checks and conditional SCM writes |
| P9 | Five limited manifest readers and editors | Native lockfiles and remaining priority managers |
| P10 | Reference module inventory | Implement remaining providers and platforms |
| P11 | Offline grouped plans | Dashboard, rebase, automerge and lifecycle parity |
| P12 | Upstream tree diff and normalized comparison | Automatic reference capture and migration PRs |
| P13 | Regression cases and exhaustive short scheduler traces | Fuzzing, property and mutation campaigns |
| P14 | Explicit safety properties | Machine proofs, bounded concurrency and runtime checks |
| P15 | Offline workload | Comparative performance and memory budgets |
| P16 | Read-only CLI | Failure recovery, live shadow runs and operational evidence |
| P17 | Build and usage instructions | Signed artifacts, SBOM, supported target verification, release |

## Decisions and experiments

The repository began with MIT licensing. Implementations use original code. The upstream pin describes module discovery only. A source count cannot establish behavioral compatibility. Captured comparisons must use the same snapshot and reference revision.

Use one immutable snapshot per plan. Returning file names and checked updates limits public output. Keep publication disabled until an independent validator can verify both manifest and generated lockfile changes against an authenticated revision. The local environment lacks Podman, so no runtime isolation claim is made.

## Verification record

- Local ohm-rust 1.100.0-18 with mold 2.37.1 passed formatting and all-target Clippy with warnings denied. CI independently uses upstream stable Cargo.
- Nextest passed 30 tests including the five-manager contract, CLI checks and 2,592 generated release permutations. The separate ignored OCI test was added for a provisioned CI runner and has not been verified locally.
- Python unittest passed 14 offline checks of comparison and inventory handling. These checks do not compare Renovo against a live Renovate run.
- [Debug benchmark](benchmark.md) produced identical output for all eleven runs. The result does not measure performance against Renovate.
- [Security evidence](security.md), [Kani harness](../verification/README.md) and [fuzz target](../fuzz/README.md) record outstanding verification. The presence of a harness is not a successful campaign.

The next critical path is authenticated end-to-end registry resolution through a job-bound proxy, a supervised workspace bridge and live package-tool tests. Keep SCM writes disabled until these controls and artifact validation are independently exercised.
The local fuzz smoke build reached the 100-second timeout while compiling dependencies. CI checks the separate locked workspace. No fuzz campaign has completed.
