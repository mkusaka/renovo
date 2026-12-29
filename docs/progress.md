# Implementation ledger

The release decision is **no-go**. Each row records a delivered slice and remaining acceptance work. A passing unit test only covers its stated boundary.

| Phase | Present | Remaining release gate |
|---|---|---|
| P0 | Rust 2024, unsafe forbidden, locked dependencies, pinned CI | Audit, coverage, target matrix |
| P1 | Pinned source inventory, snapshot comparison harness | Capture genuine reference runs and baseline |
| P2 | Typed updates and deterministic JSON report | Protocol negotiation, process cancellation |
| P3 | Scoped one-shot HTTPS metadata reads, normalized responses, loopback TLS test | Authenticated supervisor channels, worker egress, registry-specific auth flows |
| P4 | Partitioning, FIFO budget and rootless Podman CI probe and offline artifact bridge | Resolver matrix, resource and cancellation tests |
| P5 | JSON5 subset, ordered rules, preset snapshots, regex managers and migration | Templates, JSONata and matching parity |
| P6 | Pure provider interfaces and contracts | Stable external SDK, adapter feasibility |
| P7 | SemVer series, group selection, UTC cron and release age | Workspace graph, branch identity, scheduling parity |
| P8 | Manifest checks, npm leaf validation and local create-only Git CAS | Artifact checks and conditional SCM writes |
| P9 | [Native literal readers and editors](providers.md) | Native lockfiles and remaining priority managers |
| P10 | Provider matrix fixture and registry parsers | Implement remaining providers and platforms |
| P11 | Reconciliation of group and open PR snapshots | Dashboard, rebase, automerge and lifecycle parity |
| P12 | Upstream tree diff and normalized comparison | Automatic reference capture and migration PRs |
| P13 | Regression cases and exhaustive short scheduler traces | Fuzzing, property and mutation campaigns |
| P14 | Explicit safety properties | Machine proofs, bounded concurrency and runtime checks |
| P15 | Offline workload | Comparative performance and memory budgets |
| P16 | Local branch, offline plan and operator CLI | Failure recovery, live shadow runs and operational evidence |
| P17 | Build and usage instructions | Signed artifacts, SBOM, supported target verification, release |

## Decisions and experiments

The repository began with MIT licensing. Implementations use original code. The upstream pin describes module discovery only. A source count cannot establish behavioral compatibility. Captured comparisons must use the same snapshot and reference revision.

Use one immutable snapshot per plan. Returning file names and checked updates limits public output. Keep publication disabled until an independent validator can verify both manifest and generated lockfile changes against an authenticated revision. [CI run 52482993327](https://github.com/mkusaka/renovo/actions/runs/52482993327) passed the rootless OCI probe after the JSON preflight fix. This covers two disposable jobs with synthetic inputs.

## Verification record

- Local ohm-rust 1.100.0-18 with mold 2.37.1 passed formatting and all-target Clippy with warnings denied. CI independently uses upstream stable Cargo.
- An intermediate Nextest run passed 66 tests including manager contracts, CLI checks and 2,592 generated release permutations. Three environment-dependent tests are run separately.
- Python unittest passed 14 offline checks of comparison and inventory handling. These checks do not compare Renovo against a live Renovate run.
- [Debug benchmark](benchmark.md) produced identical output for all eleven runs. The result does not measure performance against Renovate.
- [Security evidence](security.md), [Kani harness](../verification/README.md) and [fuzz target](../fuzz/README.md) record outstanding verification. The presence of a harness is not a successful campaign.

The next critical path is authenticated end-to-end registry resolution through a job-bound proxy, a supervised workspace bridge and live package-tool tests. Keep SCM writes disabled until these controls and artifact validation are independently exercised.
The local fuzz smoke build reached the 100-second timeout while compiling dependencies. CI checks the separate locked workspace. No fuzz campaign has completed.
