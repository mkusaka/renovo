# Decision record

Renovo targets Renovate-compatible dependency updates. Keep implementation independent under the existing MIT license. Use upstream as a behavioral reference and avoid copying its code or tests.

## Boundaries

The planner groups changes across ecosystems. A group is an atomic publication decision. Partition it by manager and workspace before running any package tool. An npm job and a Bundler job must never inherit each other's network permissions, writable files, home or package cache. A manifest parent is only a provisional workspace key until shared lockfiles are resolved.

Only the broker may resolve credential references. The trusted proxy binds a job to the exact approved operation before authentication. Never accept a caller-selected credential. Validate every destination including redirects. Disable direct egress and reject unsupported authentication. A read policy tested with a mock transport does not establish network isolation.

Treat worker changes as proposals. Reconstruct expected manifest changes from the original snapshot, validate artifacts separately, and recheck the base before publishing. Never close existing PRs on incomplete discovery.

## Trade-offs

An always-on VM per manager would reserve resources during discovery. Use pure Rust for planning and disposable isolation for tool execution. Compare memory-time, peak memory including children, and wall time before choosing the production backend. Use static dispatch for the transport and serialize only at process boundaries. Preserve a reproducible offline path for regression tests.

## Local Git publication

Use `renovo snapshot web/package.json api/Gemfile renovate.json5` in a trusted local Git repository. Select paths explicitly. All selected regular files are read from the same HEAD commit. The command exports private manifest contents, so keep stdout out of public logs. A selected root or .github Renovate configuration becomes the config field. Supply the releases map separately and optionally include a presets object mapping names to JSON5 strings.

`renovo extract`, `renovo plan`, `renovo patch GROUP` and `renovo branch GROUP BASE_SHA` read a snapshot on stdin. Patch emits full replacement documents. Branch creates a local manifest-only commit on a content-addressed ref. Only invoke it for reviewed, trusted inputs. It neither updates lockfiles nor pushes anything.

Use a temporary private Git index instead of checkout to preserve staged, unstaged and untracked work. Compare every affected regular blob and mode to the selected base, disable hooks and filters for object creation, then atomically verify HEAD and create the new ref. A retry reuses a matching tree and parent. Diverged refs, changed bases, symlinks, stale contents and lookup warnings fail closed. The repository and Git installation must be controlled by the operator. The branch operation does not authenticate the origin of configuration or registry data.

## Atomic manifest and lockfile branches

Use `branch-locked GROUP BASE_SHA` with a trusted supervisor envelope containing `snapshot`, `candidates` and `trusted`. The snapshot includes the Git revision, manifests and their original sibling locks. Candidates map lockfile paths to untrusted worker output. The supervisor supplies trusted release records independently. See the [lockfile checks](lockfile.md). Never let a worker assemble the envelope.

The publisher recomputes the group, validates the expected manifest patch, and admits only a complete set of matching lockfile proposals. The lock evidence borrows that exact patch. Git compares original manifest and lock blobs to the base and installs one new ref only after reconstructing the entire tree. A stale revision, missing grant or unexpected lock aborts the group. This command is limited to the documented direct-leaf subsets. The earlier `branch` command remains a manifest-only preview.

## Resolve and stage one group

The supervisor can run `resolve-locked GROUP BASE_SHA` using the same envelope
as `branch-locked`, replacing `candidates` with a `runtime` policy containing
`schema`, `workers`, `capacity_mib` and `managers` as in the artifact
command. Providing both sources is an error. The runtime policy, grant
records, target repository and snapshot provenance must be trusted.

This path checks the Git revision and original blobs before dispatching any
resolver. Every planned update must have one matching grant by manager,
manifest path, package and target version. The prior sibling lock must be
present, nonempty, within input limits and match the expected format
(npm v3, Cargo v4 or RubyGems with the ruby platform and checksums).
Before dispatch, the same direct-leaf validators used at publication
check the captured base and the structure of the supplied release evidence.
They reject mismatched locked versions, unsupported Ruby statements,
wrong Cargo sources, invalid digest encodings and unsupported npm URLs.
This checks the shape of supervisor-supplied evidence without authenticating
a registry or its archives. After resolution, candidate validation repeats
these checks and verifies the complete proposed change. Cargo compares
the unchanged spans and replacement bytes in order without copying the
original lock to construct a second candidate.
Standalone artifact generation can still create a lock from scratch.

Each tool runs in an independent offline container. It verifies the
returned batch before creating a local branch and repeats the original blob
and revision checks at publication. Shared npm and Cargo workspace locks are
rejected by both locked commands. See the [workspace limits](workspaces.md).

### Paired Cargo resolver rehearsal

Two independent projects request the same crate from two starting versions.
The Git integration test uses separate file-scoped approvals. It requires a
stale second lock or a well-formed but incorrect second checksum to leave
all refs unchanged. Correct evidence must commit the four expected blobs
byte for byte. A retry reuses the commit and preserves the index and
working tree.

The ordinary `paired_cargo_candidates_are_atomic_and_file_scoped` test uses
synthetic candidate locks. To also reproduce both candidates using the host
Cargo before testing `branch-locked`, run the following from a trusted checkout.

```sh
RENOVO_TEST_OFFLINE_CARGO=1 cargo test --locked --test git paired_cargo_candidates_are_atomic_and_file_scoped
```

The opt-in comparison uses `cargo generate-lockfile --offline` on generated
empty crates, a synthetic directory source and an isolated Cargo home.
The separate provisioned `resolve_cargo_into_a_checked_branch` test exercises
`resolve-locked` with two independent rootless worker jobs under one worker
reservation. Both use synthetic checksum metadata. Neither establishes
provenance for a real registry release.
