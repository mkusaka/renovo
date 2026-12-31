# Hashed requirements: existing local and staging behavior (audit)

This records a read-only source and existing-binary comparison, then
the separately developed generic guard boundary and pending explicit
reviewed recovery. The audit of the old behavior remains unchanged.

At the fixed prior Renovo source `1c0f0eaa` (native implementation
`fbc7bba1`, built with official Rust 1.101.0; immutable binary SHA-256
`2968e22a0936a0ad300fa217eef41add7da6cf8eff2d5341505b5be3cd3cd8cc`):

- The legacy `verify-pip-hashes`/ `branch-pip-hashes` in
  `src/publish.rs::pip_hashes` independently review the strict canonical
  one/two-artifact receipt and preserve the exact original/result hashes.
  Only the latter creates a local ref through the general checked
  private-index branch constructor.
- `src/lockfile/pip/hash_set.rs` separately permits a schema-1 PEP 503
  canonical identity, preserved display spelling, 1–32 exact ordered
  hash rows and approved tag identities. It currently returns only a
  read-only proposal. The existing canonical/two-row legacy format is
  not a disjoint syntax for the newer policy: some exact hash-set
  results have the original format while admitting other wheel tags.
  Committed requirements store artifact hashes, not the receipt's
  wheel filenames, identities, metadata or verification provenance.
- `src/github.rs::check_stage` and `::stage` both use
  `src/git.rs::approved_entries`, which validates immutable local
  candidate identity, parent/tree, changed regular-file entries and
  existing companion policies; the current pipeline does not
  independently recheck a hashed requirements receipt.
  `src/git.rs::move_candidate_checked` has a distinct generic restore
  policy but no equivalent hashed requirements receipt check either.
- The ordinary custom edit guard already checks
  `lockfile::pip::protected` for matching requirements/constraints
  path names and hash options. That is distinct from the generic Git
  stage or restore contract over committed bytes.
- `tests/pip_hashes.rs::complete_hash_transaction_commits_once_and_holds_stale_inputs`
  checks exact legacy local commit, immutable worktree/index, retry
  and stale/invalid receipt rejection through `tests/support/leaf.rs`.
  It does not promise successful legacy generic stage or restore.
  The existing lockfile docs specify local ref creation, not a
  Pip-specific generic publication or recovery guarantee.

## Existing binary, disposable Git fixture only

Use the existing `tests/support/pip_hashes.json` (inert local archive
metadata only), initialize a temporary SHA-1 repository and commit the
fixture's original requirements. Bind the explicit request revision
to that commit. The existing fixed native binary produced the exact
reviewed legacy local candidate; the exact committed requirements
equaled the fixture output. The generic read-only stage check succeeded,
the local branch was withdrawn, generic restore succeeded, and the
same generic read-only stage check succeeded again. The worktree
remained unchanged. Counts: exact legacy branch 1, generic stage
before/after restore 2, withdrawal 1, generic restore 1. No external
platform, package execution, credentials or remote operations.

This documents observed behavior, not evidence of receipt-bound generic
staging/restore. It is insufficient to characterize every hashed
requirements candidate as independently reviewed from its tree alone.

## Conservative generic guard and typed legacy alternative

A new local-only explicit hash-set branch must never infer a trusted
verifier mode from the requirements text or ref identity. The separate
conservative generic stage/restore guard now inspects both
old and candidate fixed-path blobs for protected hashed requirements
using the existing requirements/constraints path family and matching
case semantics, while preserving unrelated/unhashed files and local
withdrawal. It intentionally also holds the older legacy generic
stage/restore path. The existing explicit legacy verified local branch
and its exact retry behavior remain unchanged. The generic guard checks
the same source path in both base and immutable candidate, bounded to
256 paths and 8 MiB of each blob snapshot. Missing/nonregular/unreadable
selected blobs fail closed. Native regressions for old hash removal,
new hash introduction, uppercase requirements/constraints paths,
unrelated and unchanged ordinary stage/restore, local withdrawal,
legacy exact pair and immutable worktree/index are included in the
verified focused run below.

The separate legacy commands `stage-check-pip-hashes GROUP BASE_SHA
TREE COMMIT` and `restore-pip-hashes GROUP BASE_SHA TREE COMMIT` accept
the same strict independent artifact receipt as the existing legacy
branch. They independently reconstruct the exact old/new source and
bind the actual committed single requirements blob and current HEAD.
This deliberately preserves the prior explicit legacy **one-file**
branch contract, including repositories with unrelated Python
projects. It does not prove a closed whole-project solver roster,
target compatibility, or evaluate Python dependency graphs; the
supervisor still owns those inputs. The selected changed set must be
precisely that one regular-file modification with unchanged modes and
exact candidate bytes. The live branch (for inspection) or withdrawn
recovery (for recovery), absent opposite ref, sole parent/tree, and
expected immutable base are checked. Inspection rechecks HEAD/ref
after reading and returns `reviewed_only: true` and
`remote_stage: false`; recovery uses the existing atomic local
compare-and-swap. A hash-set receipt cannot be used as a legacy
receipt. Both generic stage and generic restore stay held, even for
an explicitly reviewed or restored candidate. No remote publishing
authority is granted.

Reproducible opt-in actual local fixture:
```sh
python3 -B scripts/pip_hash_oracle.py --binary target/release/renovo \
  --reviewed-local
```
It compares exact candidate bytes and SHA-256 Git identities, typed
live/withdrawn/restored observations, generic stage/restore holds,
same-commit retry and dirty/staged preservation. Native tests additionally
exercise wrong parent, tree, mode, bytes, extra paths, wrong/stale or
other-mode receipts and changed HEAD. Their separate verified native/fixed fixture replay
is recorded below.

A [separate opt-in hash-set local branch](pip-hash-set-local-branch.md)
now defines a sealed hash-set proposal, closed original roster
(alternative requirements, constraints, Python solver/project
configuration, nonregular or ambiguous tracked paths held), exact
original bytes and local create-only ref logic. The original read-only
verifier remains independently useful when branch admission holds.
This additional branch's distinct verified native and independent Pip
offline comparison is recorded in the linked mode. New compatible
but separately typed local stage/recovery requires the same full
hash-set receipt and closed actual roster; external publication
remains absent. Its separate native and fixed actual replay, alongside
the retained strict legacy fixture, is recorded in the linked mode.

## Verified native and independent legacy/local record

At exact combined source
`3f290cb973f90bbec050634ed9cb55472a065323327cb2614e121bceb9846204`
(immutable debug executable SHA-256
`e1900ef4a1c74af7a0d43e1b3a69aea6db665542bf2b9b52b76862859ddbb7a3`),
official stable Rust 1.101.0 private package-clean Nextest passed
100/100 focused tests across fourteen binaries (551 skipped/filtered),
all-feature focused Clippy with warnings denied, formatting and diff
checks passed. Python 3.12/3.13 static fixture suites each passed 12/12.

The prior legacy audit showed unreviewed generic stage/restore success.
The new actual pinned source (Node 24.22.3, same fixed Renovate
reference) and `pip_hash_oracle.py --reviewed-local` now replayed the
four declarations, six inert archive payloads and two grouped updates.
One exact local legacy branch passed, the complete strict original
receipt produced two exact typed observations (before withdrawal and
after explicit recovery), one exact local typed restore and the
same-commit retry. Both generic stage checks and generic restore held;
the withdrawn typed observation also held. Rust regressions additionally
rechecked removals/additions of protected hash options, ordinary
unhashed/unrelated positive controls, exact legacy local retry and
withdrawal, wrong/stale complete receipts, incorrect changed candidate
bytes/modes/parent/path or current HEAD, and immutable dirty/staged
state. No package install, worker or actual remote operation was used.
