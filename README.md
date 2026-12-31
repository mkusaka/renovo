# Renovo

Renovo is an experimental Rust dependency update planner. It accepts an offline snapshot, groups updates across package managers, partitions work by manager and manifest directory, and checks proposed edits in memory. The plan command is read-only. The explicit branch command can write a local Git ref. A separate supervisor command can create a GitHub draft for an already staged commit.

## Try it

Use `renovo --help` to list commands by operation and `renovo --version` for the package version. Record the build digest separately to identify a specific commit.

Use the [ohm-rust](https://github.com/astral-experiments/ohm-rust) toolchain locally with its compiler and Cargo tools first on PATH. Linux builds use mold. CI uses stable upstream Cargo.

```sh
export RUSTFLAGS="-C link-arg=-fuse-ld=mold"
cargo run --locked -- plan < fixtures/mixed.json
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo nextest run --locked --workspace --all-features
cargo test --locked --doc
python3 -B -m unittest discover -s scripts
```

The example places npm and Bundler updates in one weekly group with separate jobs. The input is a JSON object of up to 16 MiB. Supply repository-relative file names mapped to text in `files`, a JSON5 configuration string in `config`, and version arrays keyed by datasource and package in `releases`. The output includes job proposals and diagnostics. Treat package names and paths as private. Use synthetic inputs for public reports.

Use `renovo snapshot PATH...` to export selected committed blobs from a trusted repository. Supply the release map to the snapshot before planning. Use `renovo extract` for dependency discovery or `renovo patch GROUP` to emit the complete replacement manifests for one group. The output contains private file contents. Keep it out of CI logs. After reviewing the inputs, `renovo branch GROUP BASE_SHA` creates a local manifest-only branch with an isolated Git index. Where a known committed JavaScript lock exists, this is a pending local candidate; generic staging and recovery require the corresponding reviewed lock change. All three commands read the snapshot on stdin. See [Git publication](docs/architecture.md#local-git-publication).

Only a subset of Renovate rules and simple version literals are implemented. Constraints use Rust SemVer semantics. Incomplete scans cannot authorize publication or pruning. Do not run this preview with production secrets.

## Engineering notes

- [Contributor walkthrough and provider checks](CONTRIBUTING.md)
- [Distribution status and installation checks](docs/distribution.md)
- [Read-only migration walkthrough](docs/migration-walkthrough.md)
- [Architecture and decisions](docs/architecture.md)
- [Compatibility and release boundaries](docs/compatibility.md)
- [Supported formats and omissions](docs/providers.md)
- [Sandbox limits](docs/sandbox.md)
- [Upstream inventory](docs/upstream.md)
- [Oracle comparison](docs/oracle.md)
- [Phase status and release gates](docs/progress.md)
- [Engineering acceptance and integration register](docs/acceptance.md)
- [Security evidence](docs/security.md)
- [Benchmark method and smoke results](docs/benchmark.md)
- [Budget verification](verification/README.md)
- [Manifest fuzzing](fuzz/README.md)
- [Implementation log](docs/implementation-log.md)
- [Provider inventory delta](docs/provider-inventory.md)
- [Per-capability provider evidence](docs/provider-capabilities.md)
- [Workspace graph](docs/workspaces.md)
- [Provider protocol](docs/protocol.md)
- [Planner semantics](docs/planner.md)
- [Lifecycle decisions](docs/lifecycle.md)
- [GitHub draft publication](docs/publication.md)
- [GitLab status inspection](docs/gitlab.md)
- [Read-only GitHub reconciliation](docs/github-scm.md)
- [Packaging and rollback](docs/release.md)

## Operator commands

Commands such as `plan` and `lookup` read one input from stdin. Commands such as `snapshot`, `migrate-check`, `migrate-branch`, `sandbox-check` and `stage-check` take their inputs from arguments and local state. Keep private metadata, configuration and credentials out of logs.

- [`plan-evidence`](docs/lifecycle.md#carry-plan-completeness-to-lifecycle) adds schedule and release catalog coverage to the offline plan. Check for missing lookup, SCM and artifact evidence before deciding to close any PR.
- `migrate` converts selected legacy JSON5 settings to JSON. Review changes before committing. Comments are discarded. Use `migrate --npm-auto` to make implicit npm range handling explicit. Existing global and npm strategies take precedence.
- `inspect-maintenance UNIX_SECONDS` evaluates the maintenance schedule for the configuration on stdin without updating a lockfile.
- `verify-bun-graph` checks the supplied text lockfile graph offline, including nested dependencies.
- `migrate-check PATH BASE_SHA` reports whether migration can proceed. `migrate-branch PATH BASE_SHA` creates a local branch for a checked configuration change.
- `sandbox-check IMAGE_ID` probes two disposable offline containers with the operator-approved BusyBox image.
- `inspect-best-practices` reads one JSON5 policy on stdin. It reports operational overrides and [publication holds](docs/compatibility.md#best-practices-inspection) without changing settings.
- [`inspect-best-practices --pr-limits`](docs/lifecycle.md#inspect-repository-pr-limits) checks whether an ordinary PR would fit the supplied concurrent and hourly usage. It cannot reserve or create a PR.
- `inspect-best-practices-ages` reports how 20 fixed read-only queries inherit or override release age and buffer values. Use [`--npm-checks`](docs/planner.md#inspecting-optional-npm-release-timestamps) to inspect missing publication times.
- `inspect-best-practices-groups` reports group membership and merge flags for these same probes without executing them.
- [`inspect-best-practices-composite`](docs/best-practices-composite.md) binds a finite, reviewed ordinary npm patch, shared non-major, major or independent separate-bucket scope to the original policy, lock, exact candidate identity and same-member operation previews; it never supplies an executable plan.
- [`inspect-best-practices-raw-pin-stage`](docs/best-practices-raw-pin-stage.md) compares the original raw canonical caret dev pin/replace stages without conflating selected releases, pin proposals, verified locks and literal manifest values. It is read-only. Optional exact source_catalog metadata extends finite comparisons to all 14 original caret identities while preserving default response bytes.
- [`inspect-best-practices-original-npm-branch-stage`](docs/original-ordinary-npm-branch-stage.md) independently reviews the finite original ordinary npm source branch member order, pin precedence and pending pruning against the exact metadata roster. Lookup and emitted in-range bump ages stay distinct. Optional exact retained-member literal previews preserve the default response bytes and remain in-memory only. Read-only; no artifact, worker or executable authorization.
- [`inspect-best-practices-original-source-joint`](docs/original-supplied-source-joint-progress.md) combines the exact supplied seven-file original extraction and common observed responses across the reviewed source stages, with retained members and explicit drops. It does not cover the complete public trees, write artifacts, or authorize execution.
- [`inspect-best-practices-original-complete-tree`](docs/original-complete-tree-source-discovery.md) reviews the two pinned original repository trees and exact extracted declaration occurrences, including explicit source skips. Read-only; candidate and artifact authority remain separate.
- [`inspect-best-practices-original-complete-tree-candidates`](docs/original-complete-tree-candidate-integration-plan.md) joins all exact observed occurrence responses, including cross-lane groups and repeated workflow occurrences. Finite candidate parity, no artifact or publication authority.
- [`inspect-best-practices-original-complete-tree-literals`](docs/original-complete-tree-source-literal-artifacts.md) independently reproduces the exact retained literal steps across the pinned full-tree candidate branches, separating source failures, lock workers and operational holds. It does not grant executable or publication authority.
- [`inspect-best-practices-metadata-stage`](docs/original-metadata-stage-source.md) reviews exact current identity, raw release timestamp derivation and abandonment before candidate filtering without claiming real registry history or publication authority.
- [`inspect-best-practices-package-manager-stage`](docs/pi-package-manager-scope.md) reviews the exact original Pi pnpm runtime pin, separately bound old tool and application lock graphs, finite candidate filters and literal manifest previews; it does not verify or execute a target runtime.
- [`inspect-best-practices-peer-engine-stage`](docs/original-peer-engine-scope.md) checks original wildcard peer and Node engine source behavior separately from an installed lock/runtime; source candidate previews remain read-only. The [Action extraction inventory](docs/original-workflow-inventory.md) optionally retains both exact source skips without changing legacy bytes.
- [`inspect-conan-registry`](docs/conan-identity-reference.md) reviews one exact Conan recipe and caller-attested default YAML or private channel response; it makes no registry request, solver call, lock change or publication.
- [`inspect-gitlab-component`](docs/gitlab-component-source.md) reviews one closed literal GitLab CI include component and finite caller-attested tag history, preserving partial precision and exact preview bytes; no registry, CI or publication authority.
- [`inspect-typst-coerced`](docs/typst-coerced-source.md) reviews one closed literal preview import and finite dated canonical package index, preserving exact/partial source identity and preview bytes; no general coerced comparator, live registry, Typst execution or publication authority.
- [`inspect-go-module-directive`](docs/go-directive-reference.md) reviews one exact Go language directive and optional separate toolchain against caller-attested dated release history, without runtime installation, lock resolution or publication.
- [`inspect-rust-toolchain-channel`](docs/rust-toolchain-release-reference.md) reviews one original Rust channel declaration and an exact caller-attested manifests.txt response, separating selected releases, literal replacements and toolchain availability; no rustup, tool installation or execution.
- [`inspect-eks-addon-scope`](docs/eks-addon-scope.md) reviews an exact supplied addon, requested Kubernetes version, region and nontruncated scoped response; no AWS client, credentials, cluster verification, custom file edits or execution.
- `inspect-npm-lock` checks whether an approved, in-range release catalog offers a lock-only npm update for a verified direct declaration. It cannot write a lock.
- `inspect-config` reads a JSON5 document and prints counts of unknown options, unresolved presets and validation failures. It does not print the supplied values or authorize updates.
- `releases DATASOURCE` parses a single registry response. Merge all pages before planning.
- `releases-for DATASOURCE PACKAGE` checks a package-specific registry response, including a chart selected from a Helm index.
- `releases-for-plan DATASOURCE PACKAGE` uses the same identity checks and keeps Docker release order for [equally ranked tags](docs/providers.md#docker-differential-replay).
- `releases-quay-catalog PACKAGE` joins independently acquired [complete Quay pages](docs/providers.md#offline-quay-page-catalogs) without granting another lookup.
- [Compare provider versions](docs/protocol.md#offline-provider-comparison) or [replay public snapshots](docs/public-replay.md) offline.
- `lookup --check-route` [validates a route offline](docs/security.md#check-one-route-before-provisioning-a-credential). Supply only the job and grant, with no bearer field. Success reports one checked route. It does not consume an approval or contact a registry.
- `lookup` performs a single scoped metadata read. Only the trusted supervisor may assemble this private input. Never use a checked-in grant.
- `lookup-paired` supervises a separate broker and metadata reader on Unix. Supply a single private lookup request on stdin. Only the release list is returned.
- `lookup-channel` and `read-channel` separate the registry broker from its worker using a [one-use Unix socket pair](docs/security.md#separate-broker-and-worker-processes-on-unix).
- `artifact-memory` runs a separate batch and requires a [cgroup v2 peak reading](docs/sandbox.md#measuring-worker-memory) from every worker. It returns only numeric diagnostics.
- `artifact-stats` runs the same isolated batch as `artifacts` and returns only aggregate [reservation counters](docs/sandbox.md#observe-an-isolated-batch).
- `private-artifacts` combines Linux [pinned grants and private credential files](docs/security.md#private-artifact-command-on-linux) with tracked offline jobs. Its two-record input and output file must remain private. Only aggregate counts reach stdout. Use `private-artifacts --check-scopes` with an inspection-only approval to check file bindings without network access or worker launches.
- Linux supervisors can use `tracked-artifacts DIRECTORY` and `sandbox-status DIRECTORY` for [private launch records and recovery](docs/sandbox.md#recovery-from-the-command-line).
- `plan-public` reads a [reviewed public allowlist](docs/security.md#explicit-public-plans) and fetches public versions before planning. It never accepts private credentials.
- `verify-npm`, `verify-cargo` and `verify-bundler` check [direct leaf upgrades](docs/lockfile.md) against independently obtained metadata.
- `reconcile` accepts desired groups, open PR snapshots and a completeness flag as JSON fields `desired`, `open` and `complete`. It emits decisions without changing remote state.
- `receipt` requests one reviewed public release from a fixed npm, crates.io or RubyGems endpoint. It must never receive a private package name.
- `review-digest` evaluates a [reviewed action digest or hypothetical pin](docs/planner.md). It grants no write or lookup authority.
- `verify-yarn-graph` checks a reviewed Yarn Classic dependency graph offline. It does not fetch packages or authorize lock edits.
- `inspect-uv-leaf-lock` observes the [strict fixed local uv virtual leaf record](docs/uv-leaf-lock-reference.md#native-strict-read-only-candidate) and independent receipt digests without claiming mirror/lock hash binding or publication.
- `review-uv-leaf-lock-pair` checks a [strict before/after local external-mirror leaf edit](docs/uv-leaf-lock-reference.md#separate-strict-local-external-mirror-beforeafter-pair-review) and independent receipt identities, without any lock hash/source binding or write authority.
- `review-uv-https-leaf-lock-pair` checks the distinct [exact before/after PEP503 HTTPS leaf pin and supplied hash-bound wheel bytes](docs/uv-leaf-lock-reference.md#separate-strict-https-leaf-pair-review), without invoking uv or authenticating a registry or granting publication.
- `inspect-helm-chart-lock` checks the [bounded exact Helm v3 Chart.lock digest](docs/helm-lock-audit.md#native-strict-read-only-inspector-source-candidate); it neither invokes Helm nor verifies a chart archive.
- `review-helm-chart-lock-pair` separately checks an [exact explicit HTTPS repository and before/after lock pair](docs/helm-lock-audit.md#explicit-https-authority-beforeafter-pair-review), binding supplied archive bytes to the independent index without authenticating source, metadata, runtime invocation or any publication.
- `preview-yarn-dedupe-highest` proposes a [reviewed highest-existing-version Yarn Classic projection](docs/lockfile.md#highest-existing-yarn-classic-version-preview); it does not invoke Yarn or authorize publication.
- `branch-yarn-dedupe-highest`, `stage-check-yarn-dedupe-highest` and `restore-yarn-dedupe-highest` provide a distinct strictly reviewed [standalone local lock-only transaction](docs/yarn-classic-frozen-reference.md#separate-reviewed-local-operation). They neither execute Yarn nor permit generic or remote staging.
- `review-docker-digest` checks a source-bound Docker update with separately supplied registry evidence. It returns a digest and counts only.
- `verify-pnpm GROUP BASE_SHA` reconstructs [pnpm v9-format leaf updates](docs/pnpm.md). `branch-pnpm GROUP BASE_SHA` also checks the repository layout before creating a local branch.
- `verify-pnpm-workspace GROUP BASE_SHA` returns an [offline shared pnpm proposal](docs/pnpm.md#explicit-shared-lock-proposal) for an explicit leaf-only roster. It never creates a branch.
- `branch-pnpm-workspace GROUP BASE_SHA` creates a [reviewed local shared pnpm branch](docs/pnpm.md#reviewed-local-shared-pnpm-branch) after authenticating the complete original roster. Remote staging remains held.
- `stage-check-pnpm-workspace GROUP BASE_SHA TREE COMMIT` and `restore-pnpm-workspace GROUP BASE_SHA TREE COMMIT` independently recheck the same complete shared-lock receipt, unchanged original members and exact candidate for [local inspection/recovery](docs/pnpm.md#explicit-reviewed-local-shared-workspace-inspectionrecovery). Generic stage/restore remain held.
- `verify-npm-lock-only GROUP BASE_SHA` returns a graph-preserving, independently reviewed npm lock resolution proposal without editing the manifest, running a package or creating a branch.
- `branch-npm-lock-only`, `stage-check-npm-lock-only` and `restore-npm-lock-only` use the same reviewed resolution receipt and immutable standalone root for local-only lock change, inspection and recovery. No remote authorization.
- `verify-cargo-lock-only`, `branch-cargo-lock-only`, `stage-check-cargo-lock-only` and `restore-cargo-lock-only` review the distinct standalone bare three-part default-caret Cargo lock change, with exact old/new archive receipts, unchanged manifest and immutable local tree. Exact `=` pins and unsupported workspace/registry authority remain held.
- `verify-pip-hashes GROUP BASE_SHA` and `branch-pip-hashes GROUP BASE_SHA` review explicit legacy hashed requirements; only the latter creates a local candidate. `stage-check-pip-hashes GROUP BASE_SHA TREE COMMIT` and `restore-pip-hashes GROUP BASE_SHA TREE COMMIT` independently recheck the same exact one-file receipt for [local inspection and recovery](docs/pip-hashed-local-boundary-audit.md). Generic stage/restore remain held.
- `inspect-pip-hash-set` and `verify-pip-hash-set GROUP BASE_SHA` separately verify up to 32 approved ordered artifact identities; `branch-pip-hash-set GROUP BASE_SHA` creates only an [explicit local candidate](docs/pip-hash-set-local-branch.md) after full closed committed input checks. Generic stage/restore remain held.
- `stage-check-pip-hash-set GROUP BASE_SHA TREE COMMIT` and `restore-pip-hash-set GROUP BASE_SHA TREE COMMIT` independently recheck that same complete distinct hash-set receipt and closed actual immutable roster for [local inspection/recovery](docs/pip-hash-set-local-branch.md#explicit-reviewed-local-inspectionrecovery). Neither legacy nor generic remote authority is expanded.
- `verify-gradle GROUP BASE_SHA` and `branch-gradle GROUP BASE_SHA` review the exact catalog and verification XML pair; `stage-check-gradle GROUP BASE_SHA TREE COMMIT` and `restore-gradle GROUP BASE_SHA TREE COMMIT` independently recheck the same complete receipt for [local inspection/recovery](docs/gradle-local-review.md). Generic stage/restore and actual remote authority remain held.
- `verify-nuget-lock GROUP BASE_SHA` returns a [reviewed NuGet leaf proposal](docs/nuget.md) for one explicit project and lock. It never runs MSBuild or creates a branch.
- `branch-nuget-lock GROUP BASE_SHA` separately creates a local branch for that reviewed leaf proposal only on the [closed single-project layout](docs/nuget.md#explicit-local-branch-for-a-reviewed-leaf). It cannot publish or stage without separate receipt authority.
- `restore-nuget-lock GROUP BASE_SHA TREE COMMIT` re-verifies the same complete receipts to restore only an [exact reviewed local NuGet leaf candidate](docs/nuget.md#explicit-reviewed-local-recovery). Generic recovery and remote staging stay held.
- `verify-nuget-graph GROUP BASE_SHA` checks an [explicit graph-preserving NuGet proposal](docs/nuget.md#explicit-graph-preserving-proposal) without executing a resolver or creating a branch.
- `branch-nuget-graph GROUP BASE_SHA` creates only an [explicit reviewed graph-preserving local NuGet branch](docs/nuget-graph-local-branch.md) after exact closed committed-roster verification; generic stage/restore remain held.
- `restore-nuget-graph GROUP BASE_SHA TREE COMMIT` re-verifies the complete graph receipt and restores only the [exact withdrawn local graph candidate](docs/nuget-graph-local-branch.md#explicit-local-inspection-and-recovery). It does not authorize remote stage.
- `verify-go-leaf-sums GROUP BASE_SHA` returns a [reviewed Go direct leaf checksum proposal](docs/lockfile.md#reviewed-direct-go-leaf-checksum-proposal) preserving existing sum history. It never runs Go or creates a branch.
- `branch-go-leaf-sums GROUP BASE_SHA` creates only an [explicit reviewed local Go leaf branch](docs/go-leaf-local-branch.md) after full committed-tree and exact original-blob checks. Generic stage and restore remain held.
- `restore-go-leaf-sums GROUP BASE_SHA TREE COMMIT` re-verifies the same complete Go leaf receipt and restores only the exact local recovery candidate; it does not authorize remote stage.
- `verify-swift-lock GROUP BASE_SHA` returns a [read-only reviewed Swift exact pin preview](docs/swift-exact-pin.md); it does not run SwiftPM or authorize a branch, stage or restore.
- `verify-terraform-provider-lock GROUP BASE_SHA` returns a [reviewed Terraform mirror provider lock proposal](docs/lockfile.md#reviewed-terraform-mirror-provider-lock-proposal) for a complete explicit h1 platform roster. It never executes a provider.
- `branch-terraform-provider-lock GROUP BASE_SHA` creates only an [explicit reviewed local Terraform mirror branch](docs/terraform-mirror-local-branch.md) after the exact closed committed provider root is verified. Generic stage/restore remain held.
- `restore-terraform-provider-lock GROUP BASE_SHA TREE COMMIT` rechecks the same independent full mirror receipt and restores only the [exact local withdrawn Terraform candidate](docs/terraform-mirror-local-branch.md#explicit-reviewed-local-inspectionrecovery). Remote staging remains unauthorized.
- `verify-workspace GROUP BASE_SHA` checks explicit npm members, release receipts and archive digests. `branch-workspace GROUP BASE_SHA` publishes the validated transaction to a local ref. See [workspace review](docs/workspaces.md#explicit-npm-workspace-review).
- `branch-npm GROUP BASE_SHA` edits verified direct npm leaf locks in memory. `branch-locked` accepts candidate locks and `resolve-locked` runs isolated tools. See [lock validation](docs/lockfile.md).
- `branch-npm-verified GROUP BASE_SHA` also checks npm archive bytes. `branch-verified GROUP BASE_SHA` requires byte evidence for every supplied npm, Cargo and Bundler lock update.
- `branch-gitlink BASE_SHA` updates a reviewed submodule pointer in a local Git tree. It never initializes or fetches the submodule.
- `verify-homebrew GROUP BASE_SHA` checks an approved URL, checksum and local archive. `branch-homebrew GROUP BASE_SHA` stages them together on a local branch.
- `lifecycle` proposes actions from a trusted snapshot. `dashboard` proposes an escaped Markdown body for the same input. Neither command writes an issue or merges a PR.
- `stage-check BASE TREE COMMIT` inspects approved local Git objects. Separate supervisor invocations of `github-stage`, `github-status` and `github-draft` handle staging, recovery and draft creation. The latter two require the approved PR author’s numeric `bot_id` on private stdin. See [publication](docs/publication.md).
- `stage-check-nuget-lock GROUP BASE TREE COMMIT`, `stage-check-nuget-graph GROUP BASE TREE COMMIT`, `stage-check-go-leaf-sums GROUP BASE TREE COMMIT` and `stage-check-terraform-provider-lock GROUP BASE TREE COMMIT` recheck the same full typed receipt and exact live candidate as a [read-only local observation](docs/reviewed-local-stage.md). They do not authorize remote staging.
