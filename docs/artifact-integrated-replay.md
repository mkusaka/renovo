# Integrated artifact regression: fixed 565b runtime

Independent read-only/source-only replay on 2026-12-31 using the integrated
binary SHA-256
`0ee421809d17295d7e50872cd7c84e37b3601fc5493034f6c53a36c05bb018b0`.
The actual solver/runtime tests below were rerun against that exact binary,
not inferred from prior candidate tests or CI. All inputs were fresh inert
synthetic fixtures, the fixed tool installations and independent known
archive digests. No external package/network access, publication, real
repository mutation or cluster actions occurred.

| Boundary | Fixed actual replay | Integrated native result |
| --- | --- | --- |
| Helm 3.19.0 file fixture | 2 updates + 2 locked builds; stale digest held; repeated archive metadata and lock bytes identical | consistent HTTPS digest 1, stale and local authority held 2 |
| Helm 3.19.0 private HTTPS fixture | 2 updates + 2 locked builds; 4 exact archive sets; 14 fixture requests; stale digest held before any request; 3 independent negative archive holds | existing nondefault-port inspector held both actual lock pairs |
| uv 0.13.15 | 2 locked repeats; stale lock held; no package build/install | 2 exact schema/receipt matches; stale/alternate-source/missing receipt held 3 |
| yarn-deduplicate 6.0.2 | 5 admitted exact projections and repeat no-ops; 2 known wider standalone-tool cases | 5 byte matches, 5 repeat no-ops, 5 unchanged replans, 2 wider cases held |
| Yarn Classic 1.22.22 | 16 frozen sandboxes including 10 original/deduped, 4 committed and 2 missing/corrupt negatives | standalone native byte/repeat/replan and held counts repeated exactly |

The private HTTPS solver's missing archive produced tool exit 1. Both
wrong-hash and wrong-version synthetic archives produced tool exit 0 but
were rejected by the independent exact archive-set check. The integrated
native inspector's explicit-port holds are intentional; a new read-only
receipt-bound authority review is a separate candidate, not part of this
replay result.

See [Helm](helm-lock-audit.md), [uv](uv-leaf-lock-reference.md),
[yarn-deduplicate](yarn-deduplicate-tool-reference.md) and
[Yarn Classic](yarn-classic-frozen-reference.md) for fixed inert
fixture inputs, hash-pin instructions and runtime trust boundaries.
