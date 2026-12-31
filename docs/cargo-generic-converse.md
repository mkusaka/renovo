# Generic Cargo owner-lock stage and recovery replay

The explicit standalone Cargo default-caret lock-only typed local route
has an independent actual solver and complete supplied receipt. This
separate guard closes only the structural converse in generic
stage/recovery: each changed canonical Cargo.lock must be the nearest
committed owner of a changed canonical Cargo.toml. Recovery additionally
requires actual changed regular same-mode content for both paths. It does
not certify graph/receipt provenance of generic paired candidates or open
remote publication. Read-only planning, existing paired/virtual workspace
branch creation, typed stage/restore and generic withdrawal are unchanged.

Fixed predecessor executable SHA-256:
`a4e4166090d85b1c98e131ce832b2136cb24a5d11ff1e24fea3f4b9d2563fad9`.
New production commit
`ea750db2381b59137059175d4faa7c1771a204507a6cbb4d8c1c88d4f51b01db`,
exact tested source tree
`b27be42167fb1c2dc6c2c93e4b640a8af8686646380dfd325ce67b6657023b99`
(the subsequent commits contain no Rust source changes).
New exact native executable SHA-256:
`f03b9b79773fba818c2bb883626b9379f2f5abc2747d7223e1561a47bebee97b`.

Official Nextest with the library, Cargo lock/graph, typed lock-only and
generic candidate tests, existing Node pending, npm/Yarn lock-only and
verified mixed group: **670/670 passed**, 14 documented skips. Targeted
Clippy denied warnings and passed; formatting and source diff checks
passed. Independent actual disposable Git replay repeated the same ten
cases for both SHA-1 and SHA-256. Stage/restore status pairs:

| Case | Old | New | Count |
| --- | --- | --- | --- |
| Member + shared root, nearest local lock, unrelated regular file alongside approved pair | 0/0 | 0/0 | 6 |
| Additional outer lock, unrelated lock beside valid pair, unrelated lock-only | 0/0 | 1/1 | 6 |
| Delete, symlink or mode-only root lock, mode-only matching manifest | 1/0 | 1/1 | 8 |

All 6 genuine controls still pass; all 14 negatives now hold both
generic operations. Withdrawal remains available and the rejected
restoration preserves the immutable recovery ref, candidate tree and
HEAD. Existing mixed verified group and Node workspace controls passed.

The independently pinned official Cargo 1.101.0 source/native replay
also reran on the new executable: 2 original/target locked metadata
checks, 1 byte-equivalent repeat, 1 exact-pin precise no-op, 1 injected
stale exact-pin lock rejection, unchanged bare manifest, zero builds and
registry requests; 2 typed local branches, 2 typed stage checks, 2 typed
restores, 6 bad-receipt holds across both Git formats. These are bounded
actual native/fixture results, not general package manager or publication
acceptance (AC-08 and AC-09 remain open).
