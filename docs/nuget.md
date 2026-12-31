# Reviewed NuGet leaf proposal

Ordinary `plan`, `patch` and local branch publication continue to hold
a NuGet project when it has a lock or an applicable lock setting. The
separate `verify-nuget-lock GROUP BASE_SHA` is a read-only proposal for
one independently reviewed project and its supplied ancestor props. It never evaluates MSBuild, runs
a restore, reads or writes a repository, contacts a feed, or creates a
branch. See [lock ownership](providers.md#nuget-lock-ownership).

The supervisor must authenticate the exact snapshot at the approved
revision, verify that no omitted project, ancestor props, targets,
package configuration or repository controls affect restore, and
independently attest that each updated package is a dependency-free
leaf for the complete supported framework. A matching NUPKG hash binds
the approved bytes. It does not inspect the contents for build tasks,
validate the package's publisher, or confer installation permission.

Read-only extraction may observe a configured custom manager's
declaration in the reserved NuGet lock basenames `packages.lock.json`
and `packages.<project>.lock.json` (ASCII case-insensitive). Ordinary
plan, patch, branch, staged edits and restoration cannot edit those
lock files directly. A shared declaration earlier in a group cannot
hide a later direct lock edit. Restoring a stale manifest candidate
also rechecks the original committed NuGet lock scope. Withdrawal
remains available. Direct ownership of every arbitrary custom
`NuGetLockFilePath` JSON filename requires additional independent
repository evidence and is not established by basename checks.

### Reserved lock basename guard evidence

The preceding fixed CLI allowed a synthetic custom regex manager
to change only a `packages.lock.json` resolved version while leaving
its requested value and checksum stale. At verified code revision
`a87e57d`, the focused official Rust 1.101.0 run passed all 47
ordinary cases across eight Terraform, NuGet and Git integration
binaries. This includes root default and nested named-lock basename
custom edits, a group where a shared declaration precedes a direct
lock edit, and a stale manifest candidate whose committed lock was
deleted only from the working tree. Read-only extraction remains
available, while a direct lock edit and stale manifest restoration
are refused. Withdrawal of the unreviewed local candidate remains
possible. One separate offline Cargo/Podman integration was skipped;
focused Clippy with warnings denied passed.

## Supported input

- Exactly one repository-relative `.csproj` using `Microsoft.NET.Sdk`,
  an unconditional literal `TargetFramework` like `net10.0`, and effective
  `RestorePackagesWithLockFile=true`. Up to eight supplied ancestor
  `Directory.Build.props` files can specify these supported settings.
  The nearest props implicitly supplies its settings; project properties
  override them and an empty lock property resets to the default. Every
  supplied props must follow the same unconditional property grammar,
  including more distant shadowed files. No explicit import is evaluated.
- Direct `PackageReference` entries with literal `Include` and
  `Version` attributes. Versions are stable, canonical three-part values
  with each component in NuGet's signed 32-bit range, and must resolve to that value in the original lock. NuGet interprets
  the bare declaration as a minimum constraint; the lock's requested
  value must be the corresponding `[x.y.z, )`.
- The sibling `packages.lock.json` or a reviewed `NuGetLockFilePath`
  ending in `.json`, including a central path defined in ancestor props.
  Only four fixed, case-insensitive path substitutions are understood:
  `MSBuildThisFileDirectory`, `MSBuildProjectDirectory`,
  `MSBuildProjectName` and `MSBuildProjectFile`. Resolve relative to the
  project, retaining the defining file's directory for the first property.
  Normalize separators and parent components but refuse repository
  escape, unknown substitutions, absolute paths and invalid components.
  No arbitrary MSBuild expression, external import, conditional
  item/property, central versioning, multiple frameworks, transitive
  dependencies or arbitrary metadata is evaluated.
- A version-1 lock in the canonical JSON format produced by the reviewed
  restore. It must contain one framework and exactly the direct records
  from the project. Case-insensitive package names must be unique;
  the observed package spelling is preserved. Unsupported forms remain held.
- A single JSON request with `revision`, `files`, `group`, `trusted`
  and `archives`. The latter two arrays contain one entry per update.
  All objects require their named fields; duplicate, positional and
  unknown fields are rejected. Each updated package's supervisor
  receipt has `file`, `package`, `version`, `content_hash` (canonical
  Base64 SHA-512 of the NUPKG) and explicit `leaf: true`. The matching
  archive contains `package`, `version` and `nupkg_base64`. The archive is
  hashed in bounded blocks and is not unpacked. Unknown/missing receipts,
  wrong hashes and an unchanged content hash for a new version reject
  the entire proposal.

The input is limited to 16 MiB, each manifest or props to 256 KiB, the lock to
1 MiB, and each compressed archive to 8 MiB. The aggregate encoded
archive budget is 12 MiB. At most 256 direct packages and updated
receipts are accepted.

The command returns the exact replacement project and reconstructed
lock. It checks the original manifest and lock as complete matching
inputs, preserves the original declaration bytes outside the approved
version spans, and preserves every untouched lock record. The output is
not publication approval. If the reviewed layout is incomplete, use
independent restore and review rather than removing the ordinary hold.

## Independent reference

`scripts/nuget_leaf_oracle.py` uses a pinned official .NET SDK 10.0.405.
It generates deterministic inert NUPKGs, writes a complete local-only
feed configuration, and restores separate old and new projects. No
live package feed, project from the public corpus, credentials or
package scripts participate. The untouched package remains at the same
version. The comparison checks exact output for default and explicit relative
custom locks, a nested project inheriting a central path and a nearer
empty props shadowing the root declaration. It validates each output
again with a fresh locked restore and requires unchanged props. The
native ordinary-plan hold also remains required.

```sh
python3 -B scripts/nuget_leaf_oracle.py --dotnet /trusted/dotnet --binary target/release/renovo
```

This is not a general NuGet resolver, a package safety guarantee or
authorization to enable the verified update in unattended operation.

### Local verification record

The focused official stable Rust 1.101.0 Nextest run passed 11/11
cases with no skips (seven existing lock and snapshot tests, four new
leaf tests); focused Clippy passed. Three Python oracle tests passed.
The SDK archive was obtained from Microsoft's official 10.0 release
metadata and verified against SHA-512
`04194d97c08e371b9a91fa0617ad23dc6b228d3f7c776201c01af1433d569f95f3f30c88c6617c3bbc70f54eb8b4c4333a8b02bdb3ec80fb684dce54e2a37da5`.
An independent run with .NET SDK 10.0.405 produced four base/reference
locks across the two paths, matched both native replacement pairs byte
for byte, and restored both pairs in locked mode from the synthetic
local feed. Four stale or false-leaf controls were held. Neither
comparison exercised a real package, general dependency graph, private
registry, Git branch or publication.

The reviewed snapshot still describes exactly one project. A supervisor
must independently determine whether any other committed project can
share its lock path and whether any omitted or unreviewed props, targets
or NuGet configuration affect it. A central path is not evidence of
exclusive ownership, and this command does not create or publish a branch.

### Nested and ancestor-defined lock evidence

At code revision `c85aa6c`, official stable Rust 1.101.0 Nextest
passed 14/14 targeted cases without skips and focused Clippy passed.
Four Python oracle checks passed. The pinned .NET SDK 10.0.405
comparison generated eight old/new locks for default, literal custom,
central and nearest-shadowed projects. All four native replacement pairs
matched the independent bytes and passed fresh locked-mode restores;
eight stale or false-leaf controls were held. The original props bytes
were retained. Additional independent SDK probes confirmed the
project-file and project-directory substitutions, relative backslashes,
and project-local override and reset paths. These remain read-only
single-project checks; shared ownership and arbitrary MSBuild evaluation
are not accepted.

## Explicit graph-preserving proposal

`verify-nuget-graph GROUP BASE_SHA` is a separate read-only mode.
It never changes `verify-nuget-lock`'s leaf requirement or the ordinary
planner/publisher holds. It accepts the same single-project and bounded
ancestor-props layouts, stable direct constraints, path checks, input
limits and per-update archive binding described above, but admits a
canonical version-1 lock with one framework and an independently
reviewed complete graph of up to 1,024 package records and 4,096 edges.

The supervisor must independently attest both the complete old graph
and the new framework's complete dependency metadata for each approved
archive. The graph receipt replaces `leaf` with `framework` and a
`dependencies` object mapping each observed package ID to the
canonical constraint as rendered by NuGet. An empty dependencies object
is explicit; no unknown fields, omitted receipts, surplus archives or
changed dependency entries are accepted. The exact target archive's
compressed SHA-512 is checked. A matching hash identifies the reviewed
bytes but does not itself attest extracted metadata, verify package
publisher identity, or authorize installing anything.

Every listed direct package must correspond exactly to a manifest
declaration and its original stable resolved version. Every other
record is transitive, has no direct requested value, and must be
reachable from a direct package. Package IDs are unique ignoring ASCII
case. Every edge must identify an existing record whose resolved version
satisfies its constraint; cycles, dangling records, unsupported row
types and noncanonical serialization are all held. The bounded range
grammar permits a bare inclusive minimum, an exact bracketed stable
three-part version, and open/closed interval bounds; prereleases,
floating ranges and arbitrary MSBuild expressions are refused.

On an approved direct update, only its literal manifest version and
its lock row's requested, resolved and content hash values change.
Incoming and outgoing constraints are rechecked on the resulting
graph, including a package that is both a direct root and another
package's dependency. All other records and all dependency maps stay
unchanged. A change of topology, a new transitive version, a central
package-version graph or a multi-target lock needs a separate restore
and review. A direct-wins NuGet warning is not permission to relax the
incoming constraint gate. This mode is not a general-purpose resolver
and cannot create a Git branch or publish a PR.

The independent graph fixture includes a direct package, two transitive
levels, a different version requiring a new transitive resolution,
a second direct root also referenced by an exact dependency, and a bounded
interval. Compare the pinned SDK's fresh old/new lock bytes and
locked-mode restores against the native proposal, and require the
ordinary and legacy leaf gates to continue holding those inputs.

```sh
python3 -B scripts/nuget_graph_oracle.py --dotnet /trusted/dotnet \
  --binary target/release/renovo --graph
```

### Graph-preserving verification record

At coexisting native code revision `0dbdee6` (Yarn preview plus graph
proposal), the official stable Rust 1.101.0 focused Nextest run passed
17/17 NuGet integration tests with no skips, including the previous
leaf, lock and snapshot cases. Both additional production graph-library
tests passed: bounded stable constraints and the exact 1,024-node /
4,096-edge caps with independent overflows held. Focused Clippy
covering the library, binary and both NuGet and Yarn integration
targets passed with warnings denied. Two Python graph-oracle unit tests
passed.

SDK 10.0.405 generated nine independent locks and passed nine separate
locked reference restores. The native verifier matched all four
accepted original/new manifest and lock pairs byte for byte and
passed four fresh locked-mode restores. In addition to the original
transitive, bounded-interval and two-root cases, a mixed-case graph
checked the SDK's case-insensitive record ordering and ordinal
dependency-key ordering. All five ordinary plans were held before
the proposal, all five extractions agreed, and ten explicit legacy
leaf claims remained held. Four post-proposal replans were empty,
three stale graph requests held and one intentionally different
transitive resolution held. The fixed official debug executable's
SHA-256 was
`4c66d74b99cd47fd3c53f84dd1d492138938b3d74276e8c2f3d5228e07109849`.
These are isolated synthetic inputs with a local-only source, not a
general resolver or publication certification.

The same fixed binary reran the existing leaf SDK comparison after the
shared review/archives helper extraction: eight independent locks,
four native byte matches, four locked restores and eight stale or
false-leaf holds passed. The original explicit leaf API's accepted
and rejected behavior therefore remained intact in its four reviewed
layouts.
