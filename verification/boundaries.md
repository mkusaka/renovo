# Requirement-to-evidence map

This is a traceability aid for SEC-01 to SEC-10 in
[the security register](../docs/security.md) and the P14/AC-14 acceptance
gate. It is not an authorization to publish, use real credentials or
enable connected workers. Do not mark a security requirement closed only
because its code, unit test or abstract model appears in this document.

## Scope and evidence type

| Requirement | Production boundary and independent executable checks | Formal or model evidence, with limitation | Still not established |
| --- | --- | --- | --- |
| SEC-01: real credentials remain in supervisor | [Scoped grants](../src/isolation/scoped.rs), [local resolver](../src/isolation/scoped/local.rs), [channel](../src/isolation/channel.rs), [worker guard](../src/sandbox/worker.rs), [private command tests](../tests/private_artifacts.rs): lazy resolution, redacted rejection, forbidden inherited authority and cache credential files. | No end-to-end credential noninterference proof. Buffer and accounting checks below cover resource limits, not confidentiality. | Deployment identity, external secret store and log retention; no real credential has been issued for these tests. |
| SEC-02: worker cannot write SCM | [Patch reconstruction](../src/publish.rs), [local Git](../src/git.rs), [SCM projection tests](../tests/scm_projection.rs), the [publication rehearsal](../scripts/rehearse_publication.py) and [public branch check](../scripts/public_branches.py). An artifact is validated separately from authority to publish. | [Recovery move](recovery_move.smt2) models exact-identity conditional writes; [approval window](approval_window.smt2) models complete, same-base approval observations. Both abstract real Git/SCM behavior. | Real publisher credentials, server branch policies, external PR CAS and lost responses on the target service. |
| SEC-03: job grants remain isolated | [Job partition and gateway](../src/isolation.rs), [route-policy matrix](../tests/lookup_matrix.rs), [scoped binding](../src/isolation/scoped.rs) and [workspace lookup](../tests/workspace_lookup.rs): independently match repository/workspace/manager/datasource/package fields and deny sibling alias/route substitution. | [Scoped grant model](scoped_grant.smt2) checks partitioned exact identity/removal and whole-group preflight gates at an abstract level. No proof of the full JSON/URL/credential/channel composition. The accounting models do not authenticate a grant. | Live broker authentication and the independently administered registry mapping. |
| SEC-04: exact destinations only | [Registry path rules](../src/isolation/registry_path.rs), [lookup routes](../src/isolation/lookup.rs), the gateway unit and loopback auth/redirect tests in [isolation.rs](../src/isolation.rs), and [scoped tests](../src/isolation/scoped.rs). | No theorem of TLS trust or network enforcement. | Deployment network-level allowlist, DNS/TLS configuration and real endpoint ownership. |
| SEC-05: private writable workspaces | [Job partition](../src/isolation.rs), [artifact job inputs](../src/sandbox/artifact.rs), [sandbox](../src/sandbox.rs), [worker](../src/sandbox/worker.rs), hosted rootless OCI isolation and separate worker checks. | [Scheduler/Kani tests](README.md) prove bounded reservation arithmetic, FIFO/refund properties and separate stream/encoded quotas; neither process isolation nor actual physical memory follows from these. | Target-runtime mount/UID/filesystem boundaries and physical cgroup isolation must be established independently on the supported runner. |
| SEC-06: worker egress via approved proxy only | [Offline launch specification](../src/sandbox.rs), [supervised pair](../src/isolation/paired.rs), [channel](../src/isolation/channel.rs), hosted networkless worker/TLS/OCI fixtures and credential-free public route checks. | No proof of external network reachability; launch specs alone are not a network test. | A connected deployment's dedicated proxy-only channel and network policy; offline no-egress CI does not verify that deployment. |
| SEC-07: repository policy cannot expand authority | [Trusted/local scope policy](../src/isolation/scoped/local.rs), [repository policy condition](../src/reconcile/lifecycle/repository_policy/condition.rs), [merge intent condition](../src/reconcile/lifecycle/merge_intent/condition.rs), strict lifecycle tests in their corresponding modules. | Direct Kani [quota/dashboard restriction](repository_policy.rs) (four full-width words and five Booleans) and [all-member condition](merge_intent.rs) (four members); independent [Verus logic](verus_logic.rs) and [merge recurrence](merge_intent.smt2). No model authenticates a repository policy or grants autowrite authority. | End-to-end trusted-profile provisioning, exact source authentication and target server enforcement. |
| SEC-08: authorization ends with job | [Scoped resolver](../src/isolation/scoped/local.rs), [one-shot channel](../src/isolation/channel.rs), [paired lease](../src/isolation/paired.rs), [worker cancellation](../src/sandbox/supervisor.rs) and [approval ledger](../src/sandbox/inspection/ledger.rs); delayed TLS/cancellation tests, separate process and receipt-loss recovery. | [Refund models](refund_window.smt2), [supervisor conservation](supervisor.smt2), direct [stream claims](stream_claims.rs) and [reservation harness](full_width_single.rs) cover bounded accounting after releases, not remote token invalidation. [Selector](activation_retry.smt2) and [preview recovery](preview_recovery.smt2) abstract retry state, not power-loss durability. [Scoped grant model](scoped_grant.smt2) checks a mathematical pin/lease deadline and observed revocation, not actual clock/process timing or credentials. | Termination/cancellation on the target runtime, external secret-store interruption and remote revocation after a request already started. |
| SEC-09: grouping never joins authority | [Grouping partition](../src/isolation.rs), [workspace lookup tests](../tests/workspace_lookup.rs), exact [pnpm workspace graph](../src/lockfile/pnpm/workspace.rs), all-member merge intent and independent provider-native tests. | [Exact pnpm cohort](cohort_coverage.smt2), [NuGet leaf binding](leaf_binding.smt2), [graph rank and topology](graph_topology.smt2), [Go exact ownership and history retention](go_history.smt2), [reviewed Cargo/Bundler companion owners](paired_owners.smt2), [explicit NuGet local leaf roster](nuget_leaf_roster.smt2), and [all-member condition](merge_intent.rs) check separate modeled or bounded properties. The two lockfile models assume validated identities/hashes, not full parsers, archives or grant issuance. | Entire plan→worker→SCM authorization composition across supported ecosystems; held/unimplemented provider slices are not proven. |
| SEC-10: no cross-scope private cache reuse | [Worker guard](../src/sandbox/worker.rs), [artifact workspace](../src/sandbox/artifact.rs), [scope storage docs](../docs/registry-scopes.md) and [SEC-10](../docs/security.md): current probe does not attach shared private package caches. | No cross-tenant private-cache proof. Absence of a shared private facility is not proof of a future cache implementation. | Partition/cache invalidation with independently approved scope and expiry, if such a facility is added. |

### Separate evidence classes

- **Production-linked bounded Kani:** direct source harnesses with exact input
  widths, unwinding checks, the specific capacities/lengths where stated and
  official verifier/toolchain identity in [the proof ledger](README.md). No
  unbounded queue, host filesystem, SCM API, credential or TLS proof follows.
- **Abstract Verus and SMT:** independent mathematical/Boolean invariants,
  checked executable specifications, valid state/identity assumptions and
  positive controls. Do not attribute those results to arbitrary production
  parsers or actual interleavings.
- **Concrete histories and runtime tests:** fixed Rust source, finite
  permutations, mutation controls, independent C/native provider fixtures,
  actual processes and bounded resource measurements. Each requires the
  corresponding source revision; a synthetic service is not a real target.
- **Platform evidence:** a successful hosted Linux runtime gate with exact
  checked build supplies actual rootless OCI/process/TLS evidence only for
  that host and test. The corrected
  [CI run 208](https://github.com/mkusaka/renovo/actions/runs/52966971514)
  at `c691bf9ab0cef46984486331db78db9dc4c569fc3e509eb68d16d2176c0680a5`
  passed the rootless isolation, networkless, paired and worker gates. This
  development environment could not independently establish OCI/cgroup
  isolation: it lacked the runtime/cgroup mount and its unprivileged
  network namespace launch failed. Never substitute argument validation
  for execution of these mandatory runtime checks.

- **Loom:** the separate locked verification workspace imports the actual
  scheduler algorithm with only Arc/Atomic instrumentation. Its three finite
  scenarios completed 8,465 histories of one dispatcher and two worker
  refunds, as recorded in [the proof ledger](README.md#loom-bounded-parallel-dispatcher-and-worker-refunds).
  The additional [shared supervisor and output CAS check](README.md#loom-concurrent-shared-supervisor-and-output-cas-loops)
  completed 378 real instrumented histories of concurrent grant/refund
  and cumulative byte claim, including both possible contention winners
  and full-width arithmetic. These do not establish arbitrary thread
  counts, kernel/process behavior or credential confidentiality.
- **Miri:** interpret only the covered code and test executions using the
  recorded toolchain and bounds; a result must be recorded independently
  rather than inferred from the Rust, Loom or Kani checks.

This map records where proof and runtime evidence applies; it does not
set AC-14 to complete or close any unverified deployment requirement.
