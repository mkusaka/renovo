# Security boundaries and evidence

The planner works on snapshots. Treat the repository, release data and future worker output as untrusted. Only the supervisor may choose an image, bind a job to a proxy, resolve administrator policy or supply a credential. A serialized job is a plan and cannot authenticate a caller. Keep real secrets out of snapshots, CLI input, arguments, manifests and test fixtures. Reports can include repository-controlled strings.

The registry API and the offline container probe are separate library components. No live broker, registry transport, sandboxed package installation or SCM write path is approved for production use.

| ID | Required property | Evidence in this revision | Open verification or implementation |
| --- | --- | --- | --- |
| SEC-01 | Workers never receive real credentials | Jobs have no credential fields. Only the trusted transport receives a bearer value in the mock read path. | Verify real worker environment, files, responses, errors and logs with synthetic credentials. |
| SEC-02 | Workers cannot write to SCM | Manifest validation and PR reconciliation return data only. | Isolate publisher credentials, enforce branch policy and compare the current head on write. |
| SEC-03 | Each job can use only its grants | ReadProxy checks manager and package membership. Unit tests reject a different manager. | Authenticate each job channel and bind the grant to repository, workspace, package, registry and operation. |
| SEC-04 | Credentials reach only approved destinations | Exact canonical HTTPS URL and GET only. Tests cover modified URLs and invalid endpoints. | Enforce administrator endpoint mapping, TLS verification, network policy and no redirects in a real transport. |
| SEC-05 | Writable workspaces are private | Jobs partition by manager and manifest parent. The probe requests a private temporary directory and no host bind mounts. | Resolve shared lockfile roots and verify filesystem isolation between concurrent jobs on a runner. |
| SEC-06 | Worker egress must traverse the proxy | Offline launch arguments disable networking and inherited HTTP proxy variables. | Exercise runtime network denial, then verify a dedicated proxy-only channel for connected jobs. |
| SEC-07 | Repository rules cannot expand authority | Registry grants are caller inputs separate from package rules. | Enforce policy intersection in the trusted supervisor before issuing grants. |
| SEC-08 | Authorization ends with the job | Each read checks a monotonic deadline. Revocation consumes the lease and drops its zeroizing buffer. | Tie cleanup to completion, cancellation and crashes. Verify remote token invalidation separately. |
| SEC-09 | Grouping never unions permissions | Unit tests split one group across npm and Bundler jobs, including a shared directory. | Verify independent grants throughout execution and patch collection. |
| SEC-10 | Private caches respect authorization boundaries | The probe attaches no shared package cache. | Partition any future private cache by effective access scope and verify isolation after policy changes. |

See [the offline sandbox assumptions](sandbox.md), [job and proxy tests](../src/isolation.rs) and [launch specification tests](../src/sandbox.rs). Mock and argument tests establish local behavior only. Record runtime evidence against a pinned build and provisioned runner before enabling connected jobs.
