# Implementation ledger

The release decision is **no-go**. Each row records a delivered slice and remaining acceptance work. A passing unit test only covers its stated boundary.

| Phase | Present | Remaining release gate |
|---|---|---|
| P0 | Rust 2024, unsafe forbidden, locked dependencies, pinned CI | Audit, coverage, target matrix |
| P1 | Pinned inventory, six SemVer comparisons and a grouping capture | Expand real reference corpus and baseline |
| P2 | Versioned provider messages, deterministic reports, bounded cancellation | Cross-version client matrix and crash recovery |
| P3 | Scoped one-shot HTTPS metadata reads, normalized responses, loopback TLS test | Authenticated supervisor channels, worker egress, registry-specific auth flows |
| P4 | Partitioning, FIFO budget and rootless Podman CI probe and offline artifact bridge | Resolver matrix, resource and cancellation tests |
| P5 | JSON5 subset, ordered rules, preset snapshots, regex managers and migration | Templates, JSONata and matching parity |
| P6 | Static provider trait, v1 JSON interface and matrix contracts | Stable external SDK, adapter feasibility |
| P7 | SemVer series, group selection, UTC cron and release age | Workspace graph, branch identity, scheduling parity |
| P8 | Atomic verified manifest and lockfile branches, GitHub draft checks | Artifact checks and conditional SCM writes |
| P9 | [Native literal readers and editors](providers.md) | Native lockfiles and remaining priority managers |
| P10 | Provider matrix fixture and registry parsers | Implement remaining providers and platforms |
| P11 | Offline dashboard, approval, rebase and automerge decisions | Live SCM enforcement and lifecycle parity |
| P12 | Upstream tree diff and normalized comparison | Automatic reference capture and migration PRs |
| P13 | Shared fuzz smoke, properties and six detected scheduler mutations | Fuzzing, property and mutation campaigns |
| P14 | Bounded scheduler interleavings and cancellation tests | Machine proofs, bounded concurrency and runtime checks |
| P15 | Repeatable offline workloads and configurable RSS and latency gates | Comparative performance and memory budgets |
| P16 | Operator CLI, shadow mode and rollback guide | Failure recovery, live shadow runs and operational evidence |
| P17 | Preview packaging, lockfile SBOM and candidate attestation workflow | Verify signed artifacts, supported targets, promotion and release |

## Decisions and experiments

The repository began with MIT licensing. Implementations use original code. The upstream pin binds the inventory and the two behavioral probes. A source count cannot establish behavioral compatibility. Captured comparisons must use the same snapshot and reference revision.

Use one immutable snapshot per plan. Returning file names and checked updates limits public output. Keep publication disabled until an independent validator can verify both manifest and generated lockfile changes against an authenticated revision. [CI run 52482993327](https://github.com/mkusaka/renovo/actions/runs/52482993327) passed the rootless OCI probe after the JSON preflight fix. This covers two disposable jobs with synthetic inputs.

## Verification record

- Local ohm-rust 1.100.0-18 with mold 2.37.1 passed formatting and all-target Clippy with warnings denied. CI independently uses upstream stable Cargo.
- An intermediate Nextest run passed 121 tests including manager contracts, CLI checks and 2,592 generated release permutations. Five environment-dependent tests are run separately.
- Python unittest passed 22 offline checks of comparison and inventory handling. These checks do not compare Renovo against a live Renovate run.
- [Debug benchmark](benchmark.md) produced identical output for all eleven runs. The result does not measure performance against Renovate.
- [Security evidence](security.md), [Kani harness](../verification/README.md) and [fuzz target](../fuzz/README.md) record outstanding verification. The presence of a harness is not a successful campaign.

The outstanding controls include a trusted production scheduler, resolver caches, supervised egress, independent registry provenance and verified remote publication. Keep production writes disabled while these gates remain open.
The local fuzz smoke build reached the 100-second timeout while compiling dependencies. CI checks the separate locked workspace. No fuzz campaign has completed.

## Expanded verification

The 80-manager, 70-datasource frozen snapshot passed all-target Clippy,
145 default Nextest cases and 25 Python checks. Seven environment-specific
cases are separate. See the [identifier delta](provider-inventory.md),
[workspace boundary](workspaces.md) and [paired profile](group-benchmark.md).
The two pinned npm group captures include template interpolation and
explicit release inputs. Production registry, authorization and runtime
claims require independent evidence. The runner image and registry network
can affect these checks even when the offline cases pass.
