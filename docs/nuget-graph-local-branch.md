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
mode. Any graph-specific recovery, publication, general solver worker
or remote credential action must be independently added and verified.

## Independent reproducible fixtures

```sh
python3 -B scripts/nuget_graph_oracle.py --dotnet /trusted/dotnet \
  --binary target/release/renovo --graph --branch
```

The fixed .NET SDK 10.0.405 comparison uses the same independently
generated inert local NUPKGs and SDK locks as the graph verifier, with
no real feeds or execution of package code. The additional branch mode
uses disposable SHA-1/SHA-256 Git repositories for the four admitted
graph cases (two transitive levels, a dependency that is also a
direct root, a bounded interval and mixed-case dependency ordering).
It compares the exact committed manifest/lock blobs to the independent
SDK, verifies identical retry/dirty state and generic stage/restore
holds plus withdrawal, and runs a separate locked-mode SDK restore
using the committed candidate bytes in a fresh directory. The graph
changing case must still fail before any local branch operation.
Native regressions additionally exercise custom/inherited lock paths,
unchanged props, hidden committed owners, stale or different
independently valid graph snapshots, incompatible incoming receipts and
nonregular tracked paths. None of the fixtures sends content or writes
a real remote ref.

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
