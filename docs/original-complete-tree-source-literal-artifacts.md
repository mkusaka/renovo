# Actual pinned source literal update witnesses (full original tree)

**Source-side literal evidence only, AC artifact/lock/SCM gates still open.** The same actual six complete-tree source candidate cases and 79 branches were replayed through the source file-update functions using an inert temporary fixture (Node file read permission to fixed reference + fixture, write permission to fixture only, no subprocess permission, registry responses fully mocked). For each source branch restore the captured original content, run npm `updateDependency` or nonnpm `doAutoReplace` against the actual source branch upgrades/depIndex and sequence, compare unchanged unrelated captured content, and retain exact changed file contents and per-occurrence SHA. No package manager/lock worker, workflow, runtime, download, provider or SCM operation. Source `doAutoReplace` does intermediate writes for dependency re-extraction; every write was confined to the disposable fixture and restored after the branch.

Lossless gzip evidence `fixtures/original-complete-tree-source/literal-artifacts.reference.json.gz`, decompressed SHA-256 `2c10e4b2cf0664efda6cc8df2f050e9b8e26544441a7f6ccc84cd0e5e1fdd85f`. Removing its optional `source_literal_artifact_witness` fields produces the existing fixed source witness JSON **exactly equal as decoded source data**. No old supplied-seven-file or full-tree candidate denominator/evidence changed.

| Profile/case | Source branches | Changed literal steps | Held lock-worker steps | Source literal failures | Changed file instances |
|---|---:|---:|---:|---:|---:|
| ESLint common_currents | 3 | 12 | 1 | 0 | 3 |
| ESLint all_ready | 16 | 32 | 1 | 0 | 17 |
| ESLint mixed_age | 16 | 27 | 1 | 0 | 17 |
| Pi common_currents | 4 | 4 | 2 | 1 | 2 |
| Pi all_ready | 20 | 43 | 2 | 0 | 25 |
| Pi mixed_age | 20 | 40 | 2 | 0 | 25 |
| Total | 79 | 158 | 9 | 1 | 89 |

All 168 retained source member operations accounted for, including explicit holds/failure. 78 branch literal sequences completed, one failed. Source repeated same-file checkout occurrences were **individually changed** (no unchanged duplicate steps); native exact occurrence/depIndex and per-step before/after SHA evidence is needed when binding an actual checked patch.

Two important acceptance distinctions:
- Pi current-only Docker uses-with input `ghcr.io/zizmorcore/zizmor`, depIndex 8, pinDigest synthetic digest, branch `renovate/github-actions-non-major-updates`: actual source literal `doAutoReplace` returned an error, zero files changed. Native complete-tree candidate source intent must remain visible; artifact is held. Do not convert this known source failure to a successful publication, hide it as a skipped test, or claim actual Docker availability.
- Actual source regex replacement `jdx/jactionlint v2.3.0 → jdx/arbitre v3.0.0` writes only the source annotation and version literal in workflow-lint.yml; changed file SHA `695f2a789f10d3a7dc3951658c8426ba66d2a5690d28ba8a7af5b3435729035e` in all three Pi cases. The old jdx/jactionlint release download URL and old executable/archive reference remain. This proves the exact source literal effect, **not** a runnable replacement workflow. Artifact/runtime/SCM must hold until independently verified replacement operational semantics; no workflow was executed.
- All 9 held lock-worker operations are maintenance proposals, one per ESLint scenario and two per Pi scenario (root package.json and zero-dependency pnpm-workspace.yaml share pnpm-lock owner). Preserve source proposal multiplicity without duplicate owner-bound lock-writer effects. Native must obtain a real checked maintenance lock artifact and evaluate source schedule+trusted policy before authorized disposable lifecycle, not consume these held proposals as executable.

Reproduce via `scripts/original_complete_tree_source_oracle.py` with prior fixed source metadata witness and opt-in `--source-literal-artifacts`, separate output path. Compare exact literal artifact bytes and holds when implementing typed source operation→verified patch; actual graph/lock generation and authorized disposable SCM remain independent engineering work.
