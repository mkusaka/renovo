# npm lockfile admission

`lockfile::validate_npm` checks an offline worker's proposed npm lockfile independently from the code that produced it. A trusted caller must first reconstruct the edited manifest from the authorized plan, bind the original files to the current SCM revision and supply authenticated release records for **exactly** the planned upgrades. Never derive trusted package URLs or integrity values from the candidate lockfile.

The accepted subset is npm lockfile v3 with an existing root, exact direct dependencies or development dependencies, and simple leaf upgrades. Each changed package must have an existing version, resolved URL and integrity entry. The approved release must be a strict semver upgrade, with a canonical HTTPS URL and SHA-512 integrity value. The validator rebuilds the expected JSON trees, changing only direct version declarations and the selected leaf nodes' version, resolved and integrity fields. It compares both complete trees. Object ordering and whitespace are immaterial. Duplicate keys, non-integer numbers, additional or missing graph entries, unrelated package updates and other metadata edits fail closed.

Each input is limited to 8 MiB. Workspaces, overrides, direct peer or optional dependencies, range upgrades, packages with dependency edges or lifecycle metadata, and graph reshaping need separate validation. The caller must establish that the new releases are leaves without install scripts. This check compares release metadata only. It does not download or hash tarballs, establish provenance, run a resolver, enforce file modes, or authorize publication. Other lockfile formats remain outside this validator.

## Supervisor JSON entry point

`validate_request` accepts a JSON object with a relative `file` ending in package.json, three UTF-8 strings (`original_manifest`, `original_lock`, `candidate_lock`), and an array called `trusted`. Each approved release has exactly four string fields named `package`, `version`, `resolved` and `integrity`. The input is limited to 32 MiB and 1 to 256 release records. Each approved package must match one extracted dependency. Renovo reconstructs the target through the same manifest editor used to prepare updates. The worker cannot specify an edited manifest. Only the candidate lock should come from the worker. The supervisor supplies every other field and verifies the repository revision separately.

Successful output contains the schema version, a verified flag and the number of approved upgrades. It does not grant authority to write files or create a commit. See [the end-to-end fixture](../tests/npm_lockfile.rs).

## Cargo lockfile admission

`lockfile::cargo::validate_request` accepts the supervisor envelope above with
a relative `Cargo.toml` path and trusted records containing only `package`,
`version` and `checksum` (64 lowercase hexadecimal digits). The same size
limits apply. The supervisor must independently obtain authenticated crates.io
checksums, verify that each new release is a leaf under the selected features,
and bind both input files to the same approved revision. The worker contributes
only `candidate_lock`. See [the grouped fixture](../tests/cargo_lockfile.rs).

The supported project has a single package and a flat graph. Only the
`package` and `dependencies` tables are supported. Every dependency must
use a simple stable version string such as `"1.2.3"` or `"=1.2.3"`. The
original locked version must match its literal numeric portion even when
Cargo's implicit caret semantics would permit a later release. Each lock
entry must be a unique, direct crates.io leaf in a version 4 lockfile.

Renovo reconstructs the manifest from the trusted plan, permits only strict
upgrades, and replaces the corresponding version and checksum string contents
in the original lock. Any other byte change, including reformatting or
dependency reordering, fails validation. Workspaces, aliases, path overrides,
transitive edges and alternate registries require separate support. This
check does not run Cargo, authenticate the registry, inspect crate archives,
or prove that the updated manifest resolves under a particular toolchain.

## Bundler lockfile admission

`lockfile::bundler::validate_request` uses the same envelope, input limits
and trusted fields as Cargo. Supply a relative `Gemfile` path and the
authenticated SHA-256 of each approved RubyGems archive as 64 lowercase hex
digits in `checksum`. The supervisor must verify release provenance and
leaf status independently of the worker.

This validator reads a restricted Gemfile as text. It accepts a single
`source 'https://rubygems.org'` line followed by exact pins like
`gem 'demo', '1.0.0'`. Double quotes, blank lines and comment lines are
allowed. Version strings must be stable three-part numbers. Ruby evaluation,
gemspecs, alternate sources and dynamic declarations are outside scope.

The original Gemfile.lock must contain a single flat GEM section with sorted
names, the ruby platform, exact direct dependencies, SHA-256 checksums for
every gem, and a BUNDLED WITH trailer in the accepted interval from 2.6.0
through 4.x. The validator requires the canonical LF layout in
[the synthetic fixture](../tests/bundler_lockfile.rs). It reconstructs the
entire expected lock and compares bytes. Only approved version changes in
specs, dependencies and checksums, and their new digests, can differ. The
Bundler version, platform, registry and every unrelated pin must stay intact.
No gem is downloaded, executed or installed by this check.

## Atomic group validation

`lockfile::batch::paths(group)` returns the sorted, deduplicated sibling
locks required for every planned manifest. This API accepts only npm, Cargo
and Bundler. It requires an existing package-lock.json, Cargo.lock or
Gemfile.lock in the manifest's directory. It cannot infer workspace roots.
A group with any unsupported manager or missing lock is rejected in full.

1. Capture all manifests and required locks together from one immutable SCM
   revision. The supervisor authenticates the plan and obtains release
   evidence independently of the job. Keep revision and snapshot paired.
2. Verify the manifest patch using `publish::validate`. Supply the same group
   and snapshot to `lockfile::batch::validate`, followed by the candidate
   lock map, trusted release slice, verified patch and observed revision.
3. Consume the returned `VerifiedLocks` as a unit. Its `manifests()` and
   `files()` borrow exactly the patch and candidate lock map that passed the
   checks. Recheck the base revision at publication time.

A batch release adds `manager` and `file` to each ecosystem's trusted
record. The file identifies the manifest. Use the concrete version without
a range operator, including for Cargo pins like `=1.2.3`. For example,
a synthetic approved Cargo upgrade is represented as follows.

```json
{
  "manager": "cargo",
  "file": "backend/Cargo.toml",
  "package": "example",
  "version": "1.2.3",
  "checksum": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
}
```

The batch checks exact candidate path coverage, reconstructs the planned
manifest bytes against the snapshot and consumes one authorization per
manager, manifest, package and target version. It passes each partition
through the individual validator described above. If any partition fails,
no evidence is returned. The supervisor alone supplies the release records,
snapshot, revision and group. The worker supplies only the candidate lock
bytes for its assigned job. See [the mixed group tests](../tests/lockfile_batch.rs).
