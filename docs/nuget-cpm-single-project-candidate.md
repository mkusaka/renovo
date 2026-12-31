# AC09 ordinary NuGet Central Package Management (candidate)

State: source-only design; no new SDK invocation, native code, Git lifecycle, frozen restore or CI result in this slice. Existing verified `Directory.Build.props` lock-path inheritance is not CPM and its receipt is not interchangeable.

## Fixed source and independent input

The pinned Renovate reference `lib/modules/manager/nuget/__fixtures__/two-one-reference-with-central-versions/` has `Directory.Packages.props` enabling `ManagePackageVersionsCentrally`, with `PackageVersion Include="Serilog" Version="2.10.0"`; `one/one.csproj` and `two/two.csproj` contain versionless `PackageReference Include="Serilog"`. Both have separate `packages.lock.json` files: the first has format 1 and `.NETCoreApp,Version=v5.0`, one direct requested `[2.10.0, )` record, resolved 2.10.0, and SHA512 content hash. This is a grammar witness, **not** single-project closure or a verified archive receipt. No package bytes are supplied here. The two-project original remains outside this initial mode and must hold rather than silently selecting one owner. `with-centralized-package-versions/Directory.Packages.props` is only a central declaration.

Use only the existing `scripts/nuget_leaf_oracle.py` deterministic inert source archive recipe `archive`, `prepare`, `restore`, exact SDK `10.0.405`, and versions `Demo.Leaf` 1.0.0 → 1.1.0 and `aa` 2.0.0 retained. No real package feed, install/build, package code, or new tool provisioning. Candidate tracked root comprises exactly:

- `App.csproj`: SDK `Microsoft.NET.Sdk`; target `net10.0`; `RestorePackagesWithLockFile=true`; two unconditional versionless `PackageReference Include` items.
- `Directory.Packages.props`: one unconditional `ManagePackageVersionsCentrally=true` and one `PackageVersion Include` literal for each corresponding reference; no imports, overrides, transitive pinning, conditional metadata, or framework-specific version.
- `packages.lock.json`: complete independently emitted old lock; preserve exact original file bytes in review. Format, row order, framework spelling, central/transitive fields and exact serialization **must be observed in the fixed SDK, not inferred from the older reference fixture**.

Independent candidate input changes only the central Demo.Leaf version literal. Fixed isolated SDK offline restore of old and new separately must return exact three-file maps, project bytes unchanged, `aa` central version entry and lock record unchanged, target row/version/hash as independently calculated from the exact nupkg, complete roster no extras; a third independent frozen `--locked-mode` restore must produce exact new bytes. Require unique normalized package identities and one direct record for each central reference; if runtime emits a different scope requiring a larger model, record and hold, do not normalize away semantic differences. Old/new/retained inert archive bytes are independently hashed and receipt roster exact; all three actual artifacts are required for this bounded mode. The input `global.json`, feed/config and resulting cache/obj are temporary supervisor-only support, not tracked project sources.

## Proposed native and local boundary (not implemented)

1. A new sealed CPM proposal, distinct from `LeafProposal`, whose existing changed-file invariant is `<project>, <lock>`. Read-only verifying complete root project/props/lock exact maps, plain XML grammar, exact current package ID/version, one selected central `PackageVersion` update obtained via real provider extraction (`src/providers/xml.rs`), strict full matching archive/receipt roster, actual observed canonical lock shape, no untouched entry mutation. Candidate changes are **props + lock**; project remains an unchanged reviewed identity. Recompute exact branch/group/current/target binding; `leaf=false`, unsupported source, unknown fields, duplicate IDs/rows, extra project/props/lock, unsupported XML/lock shape, stale old bytes, or incomplete archive coverage hold. Re-run semantic parsing after edit and byte comparison with independent SDK output. No runtime claim from caller-attested `leaf` alone.
2. A distinct Git adapter must verify complete committed source ownership, the exact three inputs and each blob; reject other project/central props/Directory.Build props/implicit MSBuild inputs/case aliases and unexpected reserved paths, and do not broaden existing generic scopes. Private index create-only exact expected two-path tree and same regular modes, deterministic parent; read-only reviewed stage detects exact recovered/live candidate; CAS withdraw/restore and idempotent retry must preserve worktree/index/HEAD and non-target data. No direct generic stage/restore authorization or remote publication. Use current pre-existing generic behavior as independent predecessor control.
3. Independent actual tests: two fixed SDK generations + one frozen check, no-op/same receipt and incorrect target rejection, unmatched central reference, version override, extra project, alias, malformed/duplicate versions, old/new/untouched archive mismatch; local candidate exact two-path tree, repeat, stage now/after restore and withdrawn hold, generic stage/restore hold, unchanged third project file. Repeat existing direct/inherited and graph leaf tests.

This is a finite ordinary subset: no solution/multi-project/shared central version updates, package version ranges beyond the exact supported grammar, MSBuild conditions/imports, transitive dependencies/central overrides, noncanonical lock shapes, external feeds/worker/remote. The current full AC09 remains open. Native implementation and fixed SDK comparison will follow the explicit integration/heavy slot; they are not implied by this design.

## Actual source capture (2026-12-31, separate from native)

The fixed existing SDK `10.0.405`, invoked via the new `scripts/nuget_cpm_source_candidate.py`, passed two independently generated locks and one frozen restore on the exact inert local feed. No native or Git lifecycle yet. Actual lock has **schema 2**, framework `net10.0`, row order `aa`, `Demo.Leaf`, each with exactly `type`, `requested`, `resolved`, `contentHash`; both direct. This differs from the pinned upstream old schema 1 fixture and must remain a separate mode. No normalization was performed. Fixture `fixtures/nuget-cpm-source/sdk-10.0.405.reference.json` SHA256 `6d1747a336fc174ffeccfd603996e17b2b12cb5f6356638d99f6a82ddc475d79` captures exact old/new source and emitted lock bytes, all three inert archive identities, and scope flags.

| Source | Original SHA256 | Candidate SHA256 |
|---|---|---|
| App.csproj | 8b5e961107617c16b6bec375d56ed7f00a22541941b5d344cb70e81df6708283 | unchanged |
| Directory.Packages.props | cbc2df07c71b95c09f2c972731686f142a56fc7e0d8a0c2d49b13f447d59ee | b01fb11a7ac1f3d47957517e3f4cab62a8fe0d8a5b8562daf71188b19db37a46 |
| packages.lock.json | a6606055cb30891157d1d443715ec2e3826d6c3a1b044ddad6d611178ce44c29 | 5eff71fd2bb7d33436bc5e07fec02f0ea384a81bf00d9476a46acdff1a2e44dd |

`Demo.Leaf` direct range/resolution/hash changes and the entire `aa` direct row stays identical. This actual source evidence is a prerequisite for the separate sealed native CPM verifier and local stage/restore lifecycle, not evidence that either is implemented or that a full original shared CPM repository is supported.

## Actual sealed native and local lifecycle (2027-01-01)

Implementation `src/lockfile/nuget/cpm.rs` introduces a distinct bounded schema-2 single-root mode with the complete exact three regular-file tracked roster and all old/retained/new archive SHA512 receipts. Commands `verify-nuget-cpm`, `branch-nuget-cpm`, `stage-check-nuget-cpm`, `restore-nuget-cpm` use the existing immutable candidate machinery under this separate sealed proposal; generic remote stage/restore stay held. Ordinary `withdraw-local` remains available. No source schema-1 or old leaf/graph guard change.

Actual official stable Nextest targeted library 7/7 (615 deliberately filtered), old NuGet direct guard/leaf/graph/locks/snapshot consistency CLI 33/33 (zero skipped), strict lib/bin Clippy and debug build pass. Exact immutable binary SHA256 `c486e315e5696a088d0ab81aae3d1737ebfdfd2604940cb94380bf9985bc08df` was used for the independent `scripts/nuget_cpm_native_candidate.py`; an initial test harness error (object-only JSON parser on the extract list) was fixed in the oracle only before successful reruns; production bytes unchanged.

Both SHA1 and SHA256 local Git formats passed exact SDK-derived candidate props+lock bytes, unchanged App.csproj, two read-only live reviewed-stage checks, branch create and idempotent retry, withdrawal and exact restore, 10 input holds, 2 generic stage/restore holds and a withdrawn reviewed-stage hold per format. Worktree status, index tree and HEAD remain unchanged. Each actual committed candidate also passed its own pinned SDK frozen restore. Raw evidence:

| Git format | Candidate tree | Raw SHA256 (`fixtures/nuget-cpm-source/native-*.reference.json`) |
|---|---|---|
| SHA1 | a49cc7be7762f8631b3bf1a061c6bc087897eddd | eb7c2f76d8d7cfb0e53746353b299112a43e374735762e8233b6895aab24ffce |
| SHA256 | 4094c10e8a3770365537c8d092adb8de1d3c1d7fda7f7938e716f49c8390a5ab | d772d5a42e97842be2a7baa63b2a6e014b052f9c695a58090c5bf1854bd50379 |

This closes the narrow synthetic ordinary single-project CPM lifecycle under exact receipt and default lock format, not AC09 as a whole. No external writes/publication, original shared legacy Serilog artifact, hosted integration or general multi-project support is claimed. The separate shared two-project source capture candidate remains unexecuted at this point.
