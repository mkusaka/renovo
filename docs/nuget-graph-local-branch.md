# Explicit reviewed local NuGet graph-preserving branch

`branch-nuget-graph GROUP BASE_SHA` takes the complete independent
[graph-preserving NuGet receipt](nuget.md#explicit-graph-preserving-proposal)
used by `verify-nuget-graph`. Its sealed proposal is a **distinct graph
type**, not a leaf assertion or arbitrary file map. The graph verifier
is rerun over the exact old manifest, lock, release/archive receipts
and framework dependency maps. Every old and new graph record,
reachability, selected direct version, incoming range and unchanged
dependency map must satisfy the existing bounded verifier. The command
does not solve a graph, infer missing package metadata, run MSBuild,
execute package code or authorize any external activity.

## Local branch boundary

The graph branch additionally uses the exactly same closed committed
single-project layout checks as the explicit reviewed NuGet leaf branch.
The trusted caller must authenticate the current base, complete old
resolved graph, selected target framework and actual archive's dependency
metadata independently; validating a lock and NUPKG hash is not
authentication or package safety. Every supplied original project,
lock and reviewed ancestor props blob must equal the committed data.
An omitted hidden project, lock, configuration, MSBuild source,
nonregular entry or input alias cannot grant branch authority. The
selected changed files are exactly the independently reconstructed
project and graph-preserving lock pair; every unselected transitive,
direct, dependency edge, version and content-hash record remains
unchanged.

Only after these checks does the existing private-index
content-addressed, create-only ref operation run. It rechecks current
HEAD and exact original blob bytes, creates one local candidate, and
returns that same commit on an identical retry. Dirty/staged unrelated
work and dirty reviewed input files are not used or modified. A legacy
leaf assertion cannot be substituted for the graph receipt, and receipt
data for a changed topology or an incompatible incoming constraint
cannot produce a graph branch.

Generic `stage-check` and `restore-local` still hold these artifact
changes. Local withdrawal remains available and keeps a durable
recovery ref, which prevents an ordinary candidate retry from restoring
it. Neither the leaf-specific reviewed stage/recovery command nor
ordinary Git operation is given new graph authority by this branch
mode. Remote publication, a general solver worker or remote credential
actions still require separate admission and verification.

## Explicit local inspection and recovery

`stage-check-nuget-graph GROUP BASE_SHA TREE COMMIT` is a read-only
observation of the exact live content-addressed graph candidate. It
accepts the same complete independent **graph** receipt on private stdin.
The original closed committed project and every supplied blob, matching
base, direct live ref, absent recovery and candidate tree/sole parent
must be checked anew. The entire raw diff must consist of precisely two
expected regular-file modifications with unchanged modes, and both
candidate blobs must equal the independently reconstructed pair. HEAD
and ref identity are rechecked after inspection. The result sets
`reviewed_only: true` and `remote_stage: false`; it is not an authorization
token or a lease over mutable state.

`restore-nuget-graph GROUP BASE_SHA TREE COMMIT` likewise accepts the
same complete graph receipt. It additionally requires the exact
withdrawn direct recovery ref, absent live branch, an exact tree/sole
parent and the same complete modified-path and byte checks. The existing
atomic local ref transaction verifies current HEAD, creates the exact
live branch and deletes that same recovery ref. The original worktree,
index and committed immutable objects are unchanged. A live branch
cannot be restored again by this operation. Generic stage/restore
remain held; a leaf receipt or the ordinary candidate retry cannot
substitute for the graph-specific authority. After explicit recovery,
the same candidate may receive a new local read-only inspection.

## Independent reproducible fixtures

```sh
python3 -B scripts/nuget_graph_oracle.py --dotnet /trusted/dotnet \
  --binary target/release/renovo --graph --branch --stage-check --restore
```

The fixed .NET SDK 10.0.405 comparison uses the same independently
generated inert local NUPKGs and SDK locks as the graph verifier, with
no real feeds or execution of package code. The additional branch mode
uses disposable SHA-1/SHA-256 Git repositories for the four admitted
graph cases (two transitive levels, a dependency that is also a
direct root, a bounded interval and mixed-case dependency ordering).
It compares the exact committed manifest/lock blobs to the independent
SDK, verifies identical retry/dirty state and generic stage/restore
holds plus withdrawal. Optional graph-specific stage and recovery
recheck the same complete receipts, reject withdrawn observations,
observe the explicitly restored exact commit again, and keep generic
stage rejected after recovery. The oracle runs a separate locked-mode SDK restore
using the committed candidate bytes in a fresh directory. The graph
changing case must still fail before any local branch operation.
Native regressions additionally exercise custom/inherited lock paths,
unchanged props, hidden committed owners, stale or different
independently valid graph snapshots, incompatible incoming receipts and
nonregular tracked paths. Typed stage/recovery fixtures additionally
cover different but independently valid originals, incomplete or stale
receipts, wrong parent/tree/diff/mode/bytes, live/recovery symbolic aliases,
changed HEAD and cross-mode leaf denial. None of the fixtures sends
content or writes a real remote ref. The following record covers the
earlier verified branch-only revision; the additional typed commands
require their own native and SDK record before a completion claim.

## Verified native and SDK record

At exact native source `fbc7bba1`, official stable Rust 1.101.0 fresh
private offline target focused Nextest passed 96/96 across thirteen
binaries (548 filtered/historical skips), and focused all-feature
Clippy with warnings denied, formatting and diff checks passed.
Native debug SHA-256 was
`2968e22a0936a0ad300fa217eef41add7da6cf8eff2d5341505b5be3cd3cd8cc`.

The fixed SDK 10.0.405 `--graph --branch` replay retained all nine
independent and frozen reference locks, four byte-identical native
graph pairs and native locked restores, ten legacy leaf holds, five
extraction/ordinary plan controls, four empty replans, three stale
graph holds and the changed-topology hold. The new mode created all
four exact local reviewed graph branches, checked the exact committed
pairs, returned the same commit on retry and passed four independent
locked-mode SDK restores of their committed bytes. All four generic
stage and restore requests held, all four local withdrawals succeeded
and all four withdrawn republish attempts held. The deliberate
changed-topology branch was also held. Native regressions additionally
passed the custom and inherited lock/props layouts, immutable dirty and
staged state, hidden tracked controls, independently valid but
different old graph bytes, incompatible incoming constraints and
nonregular tree entries. There was no external source, remote stage,
general solver or production publication in this evidence.

### Verified typed graph local inspection/recovery

At exact combined source
`049ff54860b425c9db0dc603e119ca5657cdd86fe41eda34727ec7dc815bc2af`
(immutable debug SHA-256
`54e05d2570848e496b8bcecd233ff47ec64134933fd1e955cbb6d3744f74f7bb`),
the official Rust 1.101.0 private package-clean Nextest run passed
85/85 focused cases across thirteen binaries (558 skipped/filtered),
including the new graph typed live/recovery/receipt/tree/diff
regressions; all-feature focused Clippy, formatting and diff checks
passed. Python 3.12/3.13 static oracle suites passed 9/9 each.

The actual fixed .NET 10.0.405
`--graph --branch --stage-check --restore` replay again matched all nine
independent/frozen reference locks, four native exact/frozen graph
pairs, four exact local graph branches/frozen reloads/retries, five
extraction and ordinary-plan controls, ten legacy leaf holds, three
stale graph holds and the graph-changing branch denial. All four
typed graph live observations succeeded; all four withdrawn typed
observations held. The same independently reviewed receipts restored
all four exact local commits, and each restored candidate passed
another typed graph observation and same-commit retry. Generic
stage/restore remained held (four each, plus all four generic stage
checks after recovery), and all eight attempts to recover an already
live candidate held. Native tests additionally passed alternate
immutable diff/bytes/modes, wrong sole parent/tree/ref and stale or
wrong graph/leaf receipts. No runtime remote staging, solver, package
code or source fetching was authorized or used.
