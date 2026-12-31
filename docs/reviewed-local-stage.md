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
