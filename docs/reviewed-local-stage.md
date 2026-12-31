# Receipt-bound local candidate inspection (read only)

The following commands inspect an exact, live, local reviewed candidate
without granting remote publishing or recovery authority:

```text
stage-check-nuget-lock GROUP BASE_SHA TREE COMMIT
stage-check-nuget-graph GROUP BASE_SHA TREE COMMIT
stage-check-go-leaf-sums GROUP BASE_SHA TREE COMMIT
stage-check-terraform-provider-lock GROUP BASE_SHA TREE COMMIT
```

Private stdin must contain the **same complete independent receipt and
original snapshot** accepted by the corresponding explicit NuGet leaf,
NuGet graph, Go leaf or Terraform provider mirror verifier and local branch constructor. A successful observation
returns the revision, tree, commit, number of modified files,
`reviewed_only: true` and `remote_stage: false`. It does not return
replacement content, a credential, a signature or a transferable
authorization. It does not communicate with a platform, change any ref,
stage an index, check out a candidate or run a package manager.

## Admission and scope

The input's selected group, revision, release/archives and exact bytes
must construct the corresponding private sealed typed proposal. The actual
base HEAD and complete committed project roster must still satisfy that
proposal's ordinary explicit local boundary:

- [NuGet leaf](nuget.md#explicit-local-branch-for-a-reviewed-leaf)
  rechecks the single project, its exact lock and reviewed unchanged
  props, including hidden tracked inputs and portable path constraints.
- [NuGet graph](nuget-graph-local-branch.md) independently rechecks the
  complete graph-preserving receipt and the same closed immutable
  project/lock/props roster; both selected files must be modified.
- [Go leaf](go-leaf-local-branch.md) rechecks the standalone project,
  the exact go.mod/sum pair, the complete committed-tree owner, control,
  nonregular and portable alias boundary.
- [Terraform mirror](terraform-mirror-local-branch.md) rechecks the
  same complete selected platform/ZIP receipt, both committed mirror
  root blobs and the full bounded standalone input roster.

The three Git identities must use one matching 40/64-character
lower-case nonzero full object-ID width. The content-addressed branch
must be a live direct ref at the approved candidate commit, with no
conflicting or recovery ref. Its actual tree and sole parent must match
the selected tree and base. The whole bounded raw diff must contain
exactly the expected modified paths and only regular-file modifications
with unchanged modes; extra, missing, duplicate, renamed, added,
deleted or mode-only objects hold. Both candidate blobs must equal the
independently reconstructed pair. When a Go target's exact checksums
are already present, one manifest diff is expected and the unchanged
sum is still read and compared. The final observation rechecks both
HEAD and candidate/ref identity.

This is a point-in-time read-only observation, not a lock or lease.
Repository/ref state can change afterwards. The supervisor remains
responsible for authenticated receipt provenance, complete dependency
semantics and separately approved operations.

The existing `stage-check` and `github-stage` continue to use their
ordinary guarded path, which holds these artifact-specific candidates
even after a successful reviewed observation. No new exception to
remote staging, platform credential admission, or generic restore is
introduced. In particular, a withdrawn candidate cannot receive a
reviewed observation. An explicitly re-verified and restored NuGet,
Go or Terraform mirror candidate can be inspected again. Generic
restore remains held for these artifact-specific candidates.

## Reproducible independent fixtures

```sh
python3 -B scripts/nuget_leaf_oracle.py --dotnet /trusted/dotnet \
  --binary target/release/renovo --branch --restore --stage-check

python3 -B scripts/nuget_graph_oracle.py --dotnet /trusted/dotnet \
  --binary target/release/renovo --graph --branch --restore --stage-check

python3 -B scripts/go_leaf_oracle.py --go /trusted/go/bin/go \
  --binary target/release/renovo --branch --restore --stage-check

python3 -B scripts/terraform_lock_oracle.py --terraform /trusted/terraform \
  --binary target/release/renovo --branch --restore --stage-check
```

These commands use the already verified pinned official .NET 10.0.405
and Go 1.27.5 SDKs, complete inert synthetic local sources and temporary
local Git repositories. Each accepted fixture rechecks the same exact
SDK-derived receipt, candidate bytes, parent/tree/ref, unchanged dirty
working tree/index and generic stage hold. Withdrawn observations must
fail; each explicit receipt-bound local recovery may produce another
valid reviewed observation. The Go pre-existing-target case verifies the one-file
diff and the independently bound unchanged sum.

Native negative fixtures additionally exercise wrong receipt, stale
HEAD, incorrect or malformed object identities, conflicting recovery,
and fabricated live branches with extra, missing, wrong-mode,
wrong-source or wrong-parent candidate objects. The pure path-set
checks separately cover expected one/two modified records and duplicate
or malformed raw diff records. None of these fixtures contacts a real
registry, external target, GitHub or user repository.

## Verified native and SDK evidence

At exact combined stage-check, Go recovery and NuGet graph branch
source `fbc7bba1`, an official stable Rust 1.101.0 fresh private
offline target passed 96/96 focused Nextest cases across 13 binaries
(548 filtered and historical skips), including the pure exact modified
path/raw mode boundary. Focused all-feature Clippy with warnings
denied, formatting and diff checks passed. The combined Python 3.13
fixture suite passed 9/9. The exact debug binary SHA-256 was
`2968e22a0936a0ad300fa217eef41add7da6cf8eff2d5341505b5be3cd3cd8cc`.

Independent fixed .NET SDK 10.0.405 leaf replay retained eight original
reference locks, four exact native outputs, four frozen restores, four
exact local branches/retries/frozen committed restores, eight negative
holds, four withdrawals and four reviewed local restores. The new
receipt-bound read-only stage check passed all four live candidates,
held all four withdrawn candidates, and passed the same four explicitly
restored candidates. Generic stage remained held before and after each
restore.

Fixed Go SDK 1.27.5 likewise retained the existing independent and
frozen leaf comparisons and four exact local candidates. Four reviewed
stage observations succeeded, including the one-manifest-diff candidate
with its exact pre-existing sum; all four withdrawn reviewed checks
held. Four explicitly restored Go candidates then passed reviewed
stage inspection again, returned the same commit and remained held by
generic stage. These SDK oracles used independent temporary roots and
local inert sources. The native forged candidate, stale receipt/HEAD,
symbolic alias and recovery-ref controls passed. This is point-in-time
local inspection evidence; neither remote staging nor a reusable
approval credential has been added.

### Separate verified graph inspection

The NuGet graph-specific mode is separately verified at the combined
native source `049ff548`, with debug-binary SHA-256
`54e05d2570848e496b8bcecd233ff47ec64134933fd1e955cbb6d3744f74f7bb`:
official targeted Nextest 85/85, focused all-feature Clippy, formatting
and diff checks. The fixed .NET SDK replay matched four exact live
graph observations, denied four withdrawn observations, restored
all four exact graph candidates by their complete original graph
receipts, then rechecked each restored live graph candidate. All four
generic stage checks after restoration still held. The full source,
receipt, immutable candidate and SDK evidence is in
[the typed graph record](nuget-graph-local-branch.md#verified-typed-graph-local-inspectionrecovery).

### Separately verified Terraform mirror pair and legacy Pip single-file review

At combined source `3f290cb9` (debug SHA-256
`e1900ef4a1c74af7a0d43e1b3a69aea6db665542bf2b9b52b76862859ddbb7a3`)
the official targeted Nextest 100/100, focused all-feature Clippy,
format and diff checks passed. The Terraform 1.17.3 actual synthetic
mirror independently verified all three exact live reviewed
observations, held withdrawn observations, restored the same three
exact original receipt-bound candidates and verified their restored
observations; generic remote stage stayed held. See the
[typed mirror record](terraform-mirror-local-branch.md#verified-typed-terraform-mirror-local-inspectionrecovery).

The separate
[legacy Pip single-file receipt mode](pip-hashed-local-boundary-audit.md#verified-native-and-independent-legacylocal-record)
uses one exact changed requirements blob instead of a paired manifest
and lock. It independently rechecks the original strict legacy
receipt and same immutable candidate/base/ref/sole-parent controls,
and its own local restore uses the existing CAS. Pinned source and
local artifact fixture replay verified both typed observations
before/after explicit recovery and the exact same commit, while
generic stage/restore remained held. It does not certify whole-Python-
project solver closure or authorize remote stage.

### Latest pure width, ASCII and raw modification predicate delegation

The unchanged previously extracted identity/expected-path/raw-path
condition bodies passed 31/31 targeted and 2/2 standalone direct
concrete tests on the earlier immutable graph-wrapper source. Its
large identity representative Kani attempt timed out. To make useful
production predicates directly provable without claiming arbitrary
map/parser loops, the newer verified TF/Pip single-artifact wrapper
base `3f290cb973f90bbec050634ed9cb55472a065323327cb2614e121bceb9846204`
now delegates to the actual pure width, ASCII byte and regular
modification mode/status predicates. The pure condition module now
checks the three equal widths before byte scanning; it still requires
nonzero values and only lowercase ASCII hex. Raw header framing and
five fields use a separately named actual production function and the
same strict `M`/unchanged regular modes predicate. The parser still
requires exact UTF-8/NUL framing, all actual paths in the expected set,
no duplicate paths and exact final set equality. The two Git-produced
oid text fields are not independently authenticated by this parser;
no authority or Git/OS/ref-CAS semantics changed. The expected-pair
map rule and sealed receipt wrappers are retained.

Initial source proposal `77ad751ea787ea1e785169451881e5f05f8ba61eeb7e84047fbfd83c45deaea2`
needed to retain the existing `BTreeSet` import for the newer
single-artifact wrapper. The actual first compile reported E0433;
that import-only correction is exact commit
`1011bfdd208a40827dce539e2063a2c8d545f178d98d641834174de8c0f35291`,
parent source SHA-256
`80121142b4382f5dc6542bdee8e496b7553ff4283f9dadeac35e988025218eb7`.
The pure [production conditions](../src/git/reviewed_stage/condition.rs)
SHA-256
`e0e18357d3590831c18193f2c088198e52c4abfe8e2d1d9591c8c3a520400d9e`
and [direct harness](../verification/reviewed_stage_conditions.rs)
SHA-256
`e30147b73124f1f21efe461567bf1d94326562b060ff02733eafeeb2ea14d590`
were unchanged by this compile-only correction.

Official Rust1.101 standalone **3/3 passed** in 0.38s. In addition to
previous whole-function concrete cases, the actual production
delegates passed 131,072 width/byte controls, 567 mode/status controls
and 15 raw header controls. Fresh package-cleaned (
39 generated Renovo files only, 173.0 MiB) isolated official Nextest
on exact corrected source **45/45** passed; 553 skipped/filtered by
target selector, actual tests8.073s, full prep/run60s. Newly compiled
library and lib-test dep-info include the extracted condition, actual
Pip and Terraform wrapper source in the same exact checkout. This
runs the actual changed production CLI/private candidate checks,
including original leaf/graph/Go positive and mismatch/forgery controls,
Pip catalog preservation and exact TF local branch, typed reviewed
stage/restore and wrong pair/override/root/roster holds. Native console
SHA-256 `fd2ec50d546d81adbe610ab31642af14faf8a3fa8d4e733d8febda271c7cb5f9`.
The separately started targeted all-feature Clippy `-D warnings`
reached `Checking renovo` and then outer42s exit124; no failed lint
reported in that time (working console SHA-256
`07daa2ea1bd8c3532e3eea16fe34ed6110cdea936dfd13bcdc32ffdb0fe0d366`).
A later exact same-source1011, same isolated checkout/target and
same selected tests/all-feature Clippy retry **actually passed exit0**
in 26s (25.51s Cargo dev profile) without warnings. The earlier
timeout remains a separate incomplete attempt, no source change or
lint weakening. Successful console SHA-256
`6def63cdd9b93a106519397b8bbc28135826935a1098a888f1787e320971e9fb`.

Pinned Kani0.69.0 / CBMC6.11.0 directly imported these same pure and
harness bytes. `reviewed_stage_widths_and_ascii_byte` (unwind2) passed
**0/50 failed** for arbitrary full-width `usize` widths and full-domain
`u8` bytes. The actual production mode/status predicate passed
`reviewed_stage_mode_status` **0/53 failed** (unwind16), for bounded
nine representative old/new mode labels and seven status labels.
`reviewed_stage_modification_header` then reached `Checking harness`
and outside32s deadline terminated the combined wrapper with exit124.
The full header parser, whole identity strings, map roster and raw set
parser **are not claimed proved**, and additional raw/header/whole-loop
harnesses remain unregistered. The proof is only the two named actual
production delegates, not the Git identity authentication, receipt bytes,
repository completeness or lifetime of an authorization/lease.
[Exact gzip console](../verification/evidence/reviewed-stage-primitives-kani.log.gz)
retains original verifier bytes; decompressed SHA-256
`13a20ac016ce8525ec228df1e07228215bfe57080c6eef2c326c0a210d60a54f`.

### Separate shared pnpm multi-file receipt observation

The [shared pnpm local observation/recovery](pnpm.md#explicit-reviewed-local-shared-workspace-inspectionrecovery)
uses a distinct sealed whole-workspace receipt rather than a pair or
single-file proposal. It requires the same complete original literal
workspace marker, all unchanged member manifests and root lock,
closed immutable layout, exact selected cohort changes and root lock
content. The whole changed-path set and blobs must agree with the
independently reconstructed candidate. Generic remote stage and
generic restore remain held. The separate [verified typed shared
workspace record](pnpm.md#verified-typed-shared-workspace-local-inspectionrecovery)
includes five actual fixed SDK-derived live observations, five
withdrawn denials, five restored observations and five exact
committed candidate frozen lockfile-only confirmations. The
previous local branch evidence alone does not establish typed recovery.

### Separate new Pip hash-set single-file mode

The [hash-set-specific local observation and recovery](pip-hash-set-local-branch.md#explicit-reviewed-local-inspectionrecovery)
reuses the exact one-file diff, immutable candidate/base/sole-parent
and direct-ref checks with a **different sealed schema-1 receipt** and
the new complete bounded closed committed requirements roster.
Generic and legacy authority remain separate. Separate native and
fixed actual offline Pip/source evidence is recorded in
[the hash-set typed verification record](pip-hash-set-local-branch.md#verified-typed-local-hash-set-inspectionrecovery);
the legacy single-file evidence alone does not establish acceptance.

### Separate Gradle catalog/verification metadata pair

The [Gradle typed local observation/recovery](gradle-local-review.md)
uses the existing exact two-file Gradle artifact receipt and known
committed catalog/verification/lock ownership guard, not a complete
Gradle dependency graph. Both original blobs are rechecked against
current HEAD, the entire exact regular-file candidate diff and both
immutable blob bytes, sole parent/tree and direct ref are required.
Generic stage/restore remain held. The separate
[verified local Gradle record](gradle-local-review.md#verified-native-and-independent-pinned-artifact-record)
includes two exact catalog/XML candidates and typed local lifecycles,
with generic stage/restore kept held; the older verified branch or
ordinary artifact guard does not alone establish the new reviewed
lifecycle.
