# Original actual complete-tree source discovery and finite branch witness

Independent source-only continuation after verified supplied-seven-files native joint gate. **Those 30 rows and the 221/103/195/26 supplied-file branch evidence remain a separate fixed denominator.** The actual public tree contains additional relevant files, not a change to that earlier test.

Pinned Renovate source `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`; complete public tree fixture from A `0c91e0a2cd3fe553b7bfa50ab098da0a34c34a7fb4c378dc89fba1e0701ad53e`, SHA-256 `5717500517c612f300260b13f0786b73fec233633e99f9facb718c84a3b3a989`. All 40 actual blob paths (20 per repository) enumerated from the pinned complete trees, seven previously supplied and twelve additional captured contents verified against tree Git blob IDs and exact SHA-256. Original supplied-source metadata witness cache SHA-256 `3e3533e1b1914a6da70b269bd16c41a05f0607f1b8c338d38f16b9ddcfe869da`. The new actual source witness JSON `fixtures/original-complete-tree-source/branch-witness.reference.json` SHA-256 `271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859`.

## Exact source manager matching/extraction

The source's own manager matching and actual extraction worker, with complete fixed path list and only approved captured content, found **no matched file missing contents**. Unmatched uncaptured files are listed rather than silently treated as read. Config excludes ESLint examples package/lock despite their actual presence. The matching manager list includes several managers with zero extracted package files; do not infer a dependency simply from a matched path.

| Profile | Managers and declarations | Total | Lookup eligible | Extraction skip |
|---|---|---:|---:|---:|
| ESLint | github-actions 2, nodenv 1, npm 17 | 20 | 19 | 1 |
| Pi | github-actions 20, nodenv 1, npm 8, regex 1 | 30 | 22 | 8 |
| Total | actual complete tree matched scope | 50 | 41 | 9 |

- ESLint: build.yml floating actions/checkout `v1`, ubuntu latest skip; .node-version `14.15.0`.
- Pi: ci.yml 5, publish.yml 5, workflow-lint.yml 10 github-actions declarations, including four repeated exact checkout literals in the same workflow, pinned zizmor action and docker input ghcr.io/zizmorcore/zizmor `v1.30.0`; six invalid runner skips and two setup-node unspecified-version skips. An actual .node-version `24.19.0` is a separate nodenv manager dependency; merely naming the file in setup-node does **not** create a github-releases lookup.
- Pi npm source has pnpm-workspace package file with 0 declarations and the same pnpm-lock.yaml, not a separately invented workspace dependency. The actual custom regex matcher extracts exactly one `jdx/jactionlint` `v2.3.0`; other apparent GHALINT/PINACT literals do not match the original configured regex.
- All 30 earlier supplied-file extraction identities are unchanged as a subset. Pre-lookup policy facts are recorded from source config with no actual source URL or registry authenticity claim.

## Actual finite source worker candidate and branch witness

All datasource/release identities and digest claims in this continuation are **fixed synthetic evidence**, with original current metadata URLs reused from the earlier source fixture and extra public-package URLs modeled, not actual registry checks. Source applies its actual extraction, fetchUpdates, flatten and branchify stages, one common response per datasource/package and controlled clock. There is no workflow, package, runtime, network, or artifact operation. The fixture SCM only supplies the exact tree path list. No unmatched digest/runner/setup-node lookup calls. Three independently named full-tree cases per repository:

| Profile/case | Flattened | Branches | Retained | Common responses |
|---|---:|---:|---:|---:|
| ESLint common_currents | 13 | 3 | 13 | 16 |
| ESLint all_ready | 35 | 16 | 33 | 16 |
| ESLint mixed_age | 35 | 16 | 28 | 16 |
| Pi common_currents | 7 | 4 | 7 | 13 |
| Pi all_ready | 56 | 20 | 45 | 13 |
| Pi mixed_age | 56 | 20 | 42 | 13 |

**202 flattened, 79 branches, 168 retained** over these six source-only cases. All six independently exercised actual source worker branches, including ready/pending distinction. Shared Node response catalog includes both engine and actual nodenv file current labels so the old isolated source scenario metrics intentionally do not carry over.

Key different contracts to implement in a distinct complete-tree native mode:
1. ESLint `renovate/pin-dependencies` contains npm pins and floating checkout `pinDigest`; `renovate/all-minor-patch` contains npm and nodenv update, with Node runtime constraint `14.16.0`. These are observed valid cross-manager groups, unlike unknown cross-lane collisions which remain held.
2. Pi same-file checkout repeated four times is retained as **four** equal-value source upgrade occurrences (actual source replacement position is null), with additional ci/publish occurrences in group. Preserve extraction ordinal/multiplicity; do not collapse same-name/current duplicates or claim occurrence spans the source did not provide.
3. Pi Docker input `ghcr.io/zizmorcore/zizmor` yields pinDigest or ordinary candidate in source group, not a GitHub tag claim. Separate typed digest evidence and exact manager/versioning semantics needed.
4. Actual regex source replacement (preset ordered rules 647–649) yields **jdx/jactionlint v2.3.0 → jdx/arbitre v3.0.0**, including common-current-only case. New name and original literal replace string are bound. Ordinary minor/major can coexist; no target registry/runtime/archive, rename, or manifest authority is implied.
5. Separate nodenv profile selection from actual runtime, setup-node file linkage from direct input, root old application/tool graph from workspace marker. Actual source file order is manager extraction order and should not be reconstructed from the older manually composed supplied-file lane order.

Remaining: native full-tree inventory/source candidate/group parity, generalized remaining source policy effects/unsupported selectors, actual input source/target metadata authenticity, workflow/regex/runtime/lock/worker artifact validation, SCM identity and write authority, formal evidence/performance. This file claims only the frozen original source-side facts; no full native repository completion.

Reproduce with `scripts/original_complete_tree_source_oracle.py --reference-root ... --tree-json ... --public-root ... --supplied-source-json ... --output ...`. The script verifies exact input tree/source hashes and all six metrics; source-only extraction can be replayed without supplying earlier metadata witness.

## Native fixed-tree extraction draft (pending exact validation)

The distinct `inspect-best-practices-original-complete-tree` CLI accepts the exact original profile, optional validated Pi supplied workflow and immutable tree fixture string. The new finite selector/occurrence extraction reuses the verified supplied root npm graph/identity, exact native workflow literal spans, nodenv provider, and raw config regex. It retains the source Github Actions two-pass ordering (uses occurrences then runner/known inputs), including repeated checkout rows, and an explicit source skip for setup-node file linkage. The new Docker version input and floating checkout are extraction-only, with all eligible rows held at the complete-tree candidate boundary. Matched managers with zero source declarations remain marked pinned-source zero-declaration boundaries, not generalized parser support. Exact source fixture hash and captured content hashes/lengths are required; no caller-supplied source report, raw registry response, artifact, or execution permission accepted.

Candidate native comparator `scripts/original_complete_tree_native_oracle.py` checks both profiles' full source manager matches, package-file ownership/lock association, ordered 50 declaration fields (41 eligible/9 skips), exact four distinct native occurrence offsets for repeated same-file checkout with null source offsets, all extraction/candidate/authority distinctions, and ten tampered-input/strict schema controls. Plain or losslessly compressed source JSON is accepted only if decompressed bytes match the fixed source SHA. Python payload dry-run and syntax done; Rust compilation/Clippy/native gates pending.

## Next candidate wiring notes (source evidence only)

The same raw Node response can support different original declarations and Node defaults. Actual full-tree source:
- ESLint nodenv raw current v14.15.0; current-only no proposal, ready/mixed both sole minor raw v14.16.0 → literal 14.16.0 (no odd-major 15).
- Pi nodenv raw current v24.19.0; baseline no proposal, all-ready minor 24.20.0 + major 26.0.0, mixed-age sole minor 24.20.0.
- Same Pi response: engine >=22.18.0 raw current v24.19.0 baseline, v26.0.0 ready/mixed. No engine proposal ready; mixed raw v26.1.0-alpha.1 → literal 26.1.0-alpha.1. Source candidate selection is not an observed installed runtime or authorization to invoke it.

A future separate common full-tree branch stage should use actual occurrence identity (manager, file, extraction ordinal, independently observed native span/offset) before ordered source candidate grouping. Equal actual source values/digests at distinct repeated checkout occurrences retain multiplicity, not dedup by name/current; source position is null and should remain null. The exact known ESLint pin/npm+Action and nonmajor/npm+nodenv cross-lane groups are positively supported source cases; other collisions remain explicit holds. Keep candidate source flags separate from trust and all runtime/artifact/write claims false.

## Native fixed complete-tree extraction exact gate (2026-12-31 UTC)

Verified source `e77756c40fea966bd14d89fda4b8e423ffdcb2ad28ed67fbb4d37328dda62784`: strict additional-file schema accepts the actual explicit size, requires it to agree with both fixed tree blob size and captured bytes, and retains the exact tree fixture SHA and original supplied root graph/profile checks. Static stage diagnostics are safe fixed messages. Exact native private target binary SHA-256 `f64897af0df6bec4933ca1694ab843bb1403375afd5b085d90f5b74a04f0e6fc`.

Actual fixed complete-tree source/native CLI comparison `scripts/original_complete_tree_native_oracle.py`: **50 declarations, 41 lookup-eligible, 9 explicit source skips, 17 manager match rows across both profiles, zero differences; 10 strict negative controls passed**, including four independent native checkout literal offsets with source replacement positions null. Targeted Ohm fmt/Nextest 657/657 passed (13 environment-dependent skips); corresponding Clippy -D warnings passed. Exact initial bin exposed a missing typed size member on approved capture fixture; corrected by validating it, no weakening. Immutable binary copied and rehashed. Full-tree candidate/artifact/actual registry/SCM remain incomplete and all new eligible rows held at that boundary; generalized matcher discovery is not claimed.

The distinct source literal artifact sequence is now measured and preserved separately in [literal artifact evidence](original-complete-tree-source-literal-artifacts.md); this still does not perform lock generation, actual runtime or workflow operations. Proceed through actual six-case candidate/79 source branch composition and checked artifact/lifecycle integration per the [AC closure worklist](original-full-tree-ac05-ac07-ac11-closure.md).

The combined pinned reference replay now captures the original supplied source once, requires its exact SHA-256, reruns the full-tree source witness, and compares the exact decompressed fixed witness before the native extraction comparison. The compressed branch witness preserves the exact original JSON bytes. The fresh supplied capture reproduced SHA-256 `3e3533e1b1914a6da70b269bd16c41a05f0607f1b8c338d38f16b9ddcfe869da`; the independent full-tree witness reproduced `271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859`.

## Full original blob capture and inert actual Git tree proof (2026-12-31)

The previous verified extraction fixture intentionally captured only source-selected dependency-related content. For actual original artifact/lifecycle testing, the remaining **11 ESLint / 10 Pi** public blobs were obtained via exact repository commit read-only GitHub file retrieval (no worktree execution), verified independently against expected Git blob SHA-1/SHA-256 and byte size, and preserved in `fixtures/original-complete-tree-source/remaining-blobs.reference.json` SHA-256 `c16b7bbbc7d8758a89bf929b015411d4d66429cd7fe0235435e993dd09d52c0c`. All 20 regular blobs in each tree are now available by combining the original supplied files, earlier fixed full-tree metadata/extra contents SHA `5717500517c612f300260b13f0786b73fec233633e99f9facb718c84a3b3a989`, and this independent remaining blob witness. Original extraction/membership scope and raw source fixture hash are unchanged.

Actual `PYTHONPATH=scripts python3 -B scripts/original_complete_tree_full_fixture.py --tree-json <fixed tree metadata> --public-root <pinned corpus>` succeeded in separate disposable repositories. Python independently calculated every blob and nested Git tree object SHA; actual Git `hash-object -w`/`mktree -z` independently matched every object and root tree, local tree listing confirmed complete roster. No checkout, source/runtime/workflow execution, remote or external writes. Results:

| Profile | Original source commit | Exact full root tree | Independent local fixture base | Files/dir | Format |
|---|---|---|---|---|---|
| ESLint | `8b38fd0dee9bfccf23cf63b02d4911f1bf218955` | `b471052086b802c7adeaeaf07ca51b741f07427f` | `70283b74d66f9d9255af58ba76c19005acaed634` |20/8|SHA-1|
| Pi | `c6ba46011a6d80355627daa47206300d048e334ebb89e4d0475d2fffb0033879` | `3cd5ddbb4e79c2ad4f532a863da689af32ea04db3fe5b331b48ce05953b365f4` | `4a91672b3b07f620b6cc79bcb78150617f0560d9386833b7337480192ea0e9ec` |20/4|SHA-256|

Local fixture commit identity is intentionally different from original source commit; unlike a projected root-only fixture, this local actual tree is byte-identical. Keep read-only source basis separate from the independently bound local fixture base/owner and artifact/approval receipt. The extra blobs provide complete original content/unchanged-path evidence, not additional inferred manager support, registry authenticity, runtime execution, or authority. Next typed original current-only pin graph handoff will require all exact unchanged paths and independent local base/tree evidence; generic pin branch path's competing-package/workspace guard must remain intact.

The integration owner separately retrieved the same 21 pinned blob contents and independently checked every byte, Git blob identity, size and SHA-256 against the canonical remaining-files fixture; all 11 + 10 matched exactly. Only the canonical fixture is retained.
