# Reviewed NuGet leaf proposal

Ordinary `plan`, `patch` and local branch publication continue to hold
a NuGet project when it has a lock or an applicable lock setting. The
separate `verify-nuget-lock GROUP BASE_SHA` is a read-only proposal for
one independently reviewed project. It never evaluates MSBuild, runs
a restore, reads or writes a repository, contacts a feed, or creates a
branch. See [lock ownership](providers.md#nuget-lock-ownership).

The supervisor must authenticate the exact snapshot at the approved
revision, verify that no omitted project, ancestor props, targets,
package configuration or repository controls affect restore, and
independently attest that each updated package is a dependency-free
leaf for the complete supported framework. A matching NUPKG hash binds
the approved bytes. It does not inspect the contents for build tasks,
validate the package's publisher, or confer installation permission.

## Supported input

- Exactly one root `.csproj` using `Microsoft.NET.Sdk`, an unconditional
  literal `TargetFramework` like `net10.0`, and
  `RestorePackagesWithLockFile=true`.
- Direct `PackageReference` entries with literal `Include` and
  `Version` attributes. Versions are stable, canonical three-part values
  with each component in NuGet's signed 32-bit range, and must resolve to that value in the original lock. NuGet interprets
  the bare declaration as a minimum constraint; the lock's requested
  value must be the corresponding `[x.y.z, )`.
- The sibling `packages.lock.json` or an explicitly declared literal
  relative `NuGetLockFilePath` ending in `.json`. No MSBuild property
  expansion, external import, conditional item/property, central
  versioning, multiple frameworks, transitive dependencies or arbitrary
  metadata is evaluated.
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

The input is limited to 16 MiB, the manifest to 256 KiB, the lock to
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
version. The comparison checks exact output for the default lock and an
explicit relative custom lock, and validates it again with a fresh locked
restore. The native ordinary-plan hold also remains required.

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
