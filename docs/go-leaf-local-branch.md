# Explicit reviewed Go leaf local branch

`branch-go-leaf-sums GROUP BASE_SHA` takes the same complete independent
receipt and original manifest/sum pair as
[`verify-go-leaf-sums`](lockfile.md#reviewed-direct-go-leaf-checksum-proposal).
It constructs a create-only local Git branch only after the private sealed
Go leaf proposal succeeds and a separate committed-tree boundary is checked.
It does not accept an arbitrary replacement file map, execute Go,
fetch a module, regenerate vendor files, stage remotely or authorize
generic recovery.

## Immutable local admission

The supplied base must be the current repository-root HEAD. Both
original regular committed blobs (`go.mod` and sibling `go.sum`) must
equal the exact independently reviewed snapshot. The full base tree is
walked; a hidden or deleted working-tree owner cannot disappear from that
inspection. The closed profile admits only one module pair. It holds
other module/checksum/workspace files, alternate `.mod`/`.sum`/`.work`
files, vendor directories, Go runtime/configuration markers (including
alternate tool-control files), symlink/submodule entries, and a Go
source file outside the selected nested module. Ordinary unrelated
regular documents are permitted. Portable ASCII paths and all
ancestor prefixes must have a single exact case spelling; file-directory
collisions, reserved device names and trailing-dot/space aliases hold.
The scan is capped at 4,096 tracked entries, 512 bytes per path,
32 components per path, and 8 MiB of exact/folded alias-name bytes,
in addition to the common streamed tree limits.

The archive receipt and reviewed canonical Go module rules remain exactly
those of the existing read-only proposal. It requires each old direct
module's archive/checksum evidence and each selected new release's
evidence, and preserves checksum history rather than invoking a general
module solver. The supervisor must still authenticate the archive
inventories, complete source/import graph and build/platform constraints
at the fixed revision; a hash and a path roster do not establish those
facts. The local tree boundary is not a Go language or dependency solver.

## Result and recovery

The exact expected manifest/sum bytes are committed through the existing
private-index, content-addressed create-only tree publisher. The HEAD,
existing direct candidate/recovery ref state and original blob bytes are
rechecked before CAS. Staged and unstaged user state are preserved; no
candidate is checked out. A repeated identical branch returns the same
commit. In the case where the two target checksum rows already exist and
agree with the independently reviewed new receipt, the sum bytes are
unchanged and the candidate has only a manifest byte difference. Both
original and output files remain bound; the absence of a sum diff is
not a generic manifest-only bypass.

Generic `stage-check` and `restore-local` still hold Go artifact changes;
local withdrawal remains available and its durable recovery ref prevents
a subsequent ordinary repeat from re-creating the branch. A future
explicit receipt-bound recovery or actual remote stage needs its own
independent authorization and verification.

## Reproducible boundary comparison

```sh
python3 -B scripts/go_leaf_oracle.py --go /trusted/go/bin/go \
  --binary target/release/renovo --branch
```

The fixture independently uses the fixed official Go SDK 1.27.5, a
complete synthetic local `file://` module proxy, fresh isolated caches
and remote lookup/toolchain download disabled. The additional branch
mode compares four SHA-1/SHA-256 disposable Git layouts against the
existing independently produced manifest and checksum pairs, checks the
exact committed bytes, same-commit retries, dirty index/worktree
preservation, generic stage and restore holds, and withdrawal/recovery
behavior. It then independently replays the actual Go module commands
against the exact committed result in a fresh local-only directory
and requires no resulting manifest or checksum changes. The historic
pre-existing-target case checks the valid unchanged sum and one-file
Git diff. No real project, credential, remote branch, package build or
publication participates in this comparison.

## Native and fixed SDK verification record

At coexisting Go local-branch and Swift exact preview source `4a1c4ccf`,
official Rust 1.101.0 focused Nextest passed 60/60 across eight
integration targets and two selected pure boundary tests, with 550
filtered/historical skips (549 other library tests and one existing
locked-offline worker case). Focused all-feature Clippy with warnings
denied, formatting and diff checks passed. Python 3.12/3.13 fixture
comparisons passed. The exact debug binary SHA-256 was
`cc1406a608cabece2ea767537626ac31bf7552c8ba02ad9e032021234feab475`.

The actual fixed SDK 1.27.5 local-only replay retained the prior four
independent default checksum pairs, four native byte matches and fresh
verification repeats, complete checksum coverage, ordinary holds,
empty replans and stale holds, one old baseline and one separate tidy
reference. The new explicit mode created all four reviewed local
branches, verified all four exact committed pairs, four same-commit
retries and four fresh Go verification repeats using the exact committed
bytes. One branch correctly changed only the manifest because the
complete new sum was already recorded. All four generic stage requests
were held, all four withdrawals succeeded, all four generic restores
and withdrawn republish attempts were held. Native regression tests also
hold hidden tracked work, vendor, alternate module/configuration
files, extra modules, foreign sources, path aliases, nonregular entries
and wrong base/receipt/committed bytes, with staged and dirty state
preserved. This is local branch/receipt evidence, not external stage,
general Go graph or package execution evidence.
