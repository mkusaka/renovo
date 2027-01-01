# AC09 shared two-project NuGet CPM ownership (source-only feasibility)

This is a separate design after the single-project exact schema-2 native candidate. No additional SDK invocation or implementation in this slice. The fixed original `two-one-reference-with-central-versions` corpus provides real source grammar and ownership: root `Directory.Packages.props` with `ManagePackageVersionsCentrally=true` / Serilog 2.10.0; `one/one.csproj`, `two/two.csproj` both versionless direct Serilog references; each has its own `packages.lock.json`. Both are legacy net5.0 schema 1. Their exact public package archive bytes are absent, so **original whole artifact remains unverified**; do not invent archives from the lock hashes or change the source corpus to make a green comparison.

A distinct controlled synthetic comparison could reuse the already verified inert `Demo.Leaf` 1.0.0 → 1.1.0 and `aa` 2.0.0 archives and existing pinned SDK10.0.405 offline recipe. Proposed tracked root roster exactly five regular paths:

- `Directory.Packages.props`: unconditional canonical CPM, central `Demo.Leaf` and `aa` version literals.
- `one/One.csproj`: unconditional versionless `Demo.Leaf` + `aa`, target net10.0, explicit default lock enabled.
- `two/Two.csproj`: unconditional versionless `Demo.Leaf`, target net10.0, explicit default lock enabled.
- `one/packages.lock.json`, `two/packages.lock.json`: separate complete owner records with independent exact SDK emission.

Require old and new restores of **both** projects within identical same-root source maps (four solver invocations; exact pinned SDK, one inert local feed, no inherited config/network/runtime depending on existing approved scope). For every solver invocation assert all input files byte-identical; after both old/new owner outputs, verify both locks each independently contain the exact local versionless reference roster and central versions/hashes (one retains `aa`, the other has no `aa` row). Record whichever schema, framework keys, row order and fields actually emit; the single-project schema-2 result is a plausible expectation, not a result for this scope. Both project files must remain unchanged. Then two exact per-project frozen restores of the actual complete candidate, preserving each other's expected lock bytes. Bound tool usage in a later explicit slot; no current SDK runtime action.

If successful, a new sealed shared CPM proposal must require one central update with **all affected owner locks**, exact union of project references matching central package IDs, complete normalized unique archive/receipt keys for the old and target/retained rows, and exact same-root current/target plan ownership (no projects outside provided scopes). Treat a single selected owner with a missing second affected lock as incomplete even when its own content hash is valid. The second owner may have different dependencies/record roster; verify both independently. Candidate would modify exactly three regular files (root props + both owner locks) and preserve the two project blobs. Use only a distinct typed local exact three-path lifecycle; the existing single-CPM two-path proof and generic guard cannot be reused as authorization. Complete committed root must reject hidden/extra project, deeper nearest CPM props/shadow settings, aliases, custom lock paths, imports/conditions, solutions, other reserved files, unsupported schema and framework, and mismatched old/new receipts. Keep generic stage/restore and remote policy unchanged. No cross-project solver, project references, runtime, external publication, installed package code, or new environment in this scope.

Priority: finish actual native single-project and local frozen candidate before considering/authorizing this second source capture. If existing fixed SDK and closed inert input cannot produce the full two-owner byte roster without widening environment scope, leave the shared mode unimplemented. The original Serilog/net5.0 fixture remains separate even if the synthetic two-project comparison succeeds.

## Actual shared source comparison (2027-01-01)

`python3 -B scripts/nuget_cpm_shared_source_candidate.py --dotnet /trusted/pinned/dotnet` ran against the existing exact SDK10.0.405 and deterministic inert local feed. Exit0: four independent old/new owner locks generated in the same shared roots, two actual frozen restores, source comparison true. Earlier sibling lock remained exact throughout each sequential two-owner restore. Both actual locks are schema 2/net10.0; owner `one` has ordered direct `aa`, `Demo.Leaf`, owner `two` only direct `Demo.Leaf`. No normalization or synthesized lock bytes. Three archive SHA512 receipts exactly match old, target and retained rows. The first owner's old/new lock bytes exactly match the previous single-project SDK comparison.

| Path | Original SHA256 | Candidate SHA256 |
|---|---|---|
| Directory.Packages.props | cbc2df07c71b95c09f2c972731686f142a56fc7e0d8a0c2d49b13f447d59ee | b01fb11a7ac1f3d47957517e3f4cab62a8fe0d8a5b8562daf71188b19db37a46 |
| one/One.csproj | 75fe584f102b7e0b941f1447e051c234dbcd8b608e83c3bb3776ee8774d08e4a | unchanged |
| one/packages.lock.json | a6606055cb30891157d1d443715ec2e3826d6c3a1b044ddad6d611178ce44c29 | 5eff71fd2bb7d33436bc5e07fec02f0ea384a81bf00d9476a46acdff1a2e44dd |
| two/Two.csproj | 17b5cfba8472ef4733d7af4d6b4e66b2c3c0744d91ec179188c119d42e864775 | unchanged |
| two/packages.lock.json | 3cfd8583fdd9f672a90146f62af1f4a98afa03c3994c8d03bfc1434051b6a305 | cd2e9e25d9250d0df21d62ed781b356648a9232bcf6c993b97b456c5f98df633 |

Raw exact fixture `fixtures/nuget-cpm-source/shared-sdk-10.0.405.reference.json` SHA256 `af2f60cacc217b394104581ef4824b503a37708327ea38d46b298985a26a8f6c`. This verifies the controlled two-owner solver source prerequisite only; the shared native proposal/typed exact-three local Git lifecycle still unimplemented at this checkpoint, original net5.0 Serilog fixture archive absent, no hosted/external publication claim.

## Actual native shared lifecycle (2027-01-01)

The separate `nuget::cpm::shared` sealed proposal implements the exact five root paths and one version change affecting both owners. The complete old/target/retained archive receipts are consumed once across the union (shared old archive hash must match both owner locks); each lock re-render is constrained by that owner's exact current direct reference subset. `verify-nuget-cpm-shared`, `branch-nuget-cpm-shared`, `stage-check-nuget-cpm-shared`, `restore-nuget-cpm-shared` are distinct from the single-project two-path mode and ordinary generic authority.

Actual official stable library targeted tests 8/8 (615 selected-out), old NuGet leaf/graph/locks/direct guard/snapshot consistency CLI 33/33 (zero skipped), strict lib/bin Clippy and debug build all passed. Independent native replay using immutable binary SHA256 `ca353dc496b043fab44b08330f9ae5bcaebe8f1afc0ddebb0ff2603b9efc487e` passed both Git formats: exactly three modified files and two unchanged versionless project files, create/retry, two live reviewed stage observations, withdrawal and exact typed restore, 14 input holds (including the predecessor single-mode denial), hidden extra committed owner hold, two generic stage/restore holds and withdrawn reviewed-stage hold per format; index/HEAD/dirty worktree unchanged. Two actual pinned SDK frozen owner restores ran independently on each committed candidate (four total), byte-exact. Pre-existing single CPM native replay in both Git formats on the same binary also passed without a new SDK invocation.

| Git format | Exact candidate tree | Raw actual SHA256 (`fixtures/nuget-cpm-source/shared-native-*.reference.json`) |
|---|---|---|
| SHA1 | 47115ce9aeef5a5236164e09b8d1ab0d3b2ea360 | 17c5ebee3da9d6fd5b4538c066f9af7c2e0662924e539c8a04f7a9bc61cb4dd0 |
| SHA256 | b3f962b36aa9535e4da86a13ea0ceefa443fdaf2dfdde2ec411841cc9a0ba2e1 | 6bd8133142387d980d70b79f5b77fe78f2d16534b435698f07e3469b2688911c |

No external artifact writes, actual original Serilog/net5.0 archive validation, arbitrary multi-project/project-reference/conditional/MSBuild graph support, remote publication, or complete AC08/09 is claimed. This is a real controlled two-owner same-root ordinary artifact lifecycle with a closed exact roster; broader project layouts remain held.
