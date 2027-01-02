# Ordinary work recovery, 2027-01-02 UTC

At 04:21 UTC the existing execution environment reconnected with an executor-key
change. The prior workspace, unpushed Git objects, temporary binaries and
unarchived logs were absent. This is not a test failure or a successful
verification of the unpushed work. No original checkout path was reused.

Remote main was independently compared to
`dfe853bef5a51567caea19f6f8e8ebe758e90faefedcdd36a03cfc6a1f9c4157`:
0 ahead, 0 behind, tree
`f625356660091396cc82583c557311bfa302aa51ee8550cbff1145880833a47e`.
The existing 31 ordinary remote candidate branches were present. The lost
combined head `b785b75df4b72786de3db756fd6483ab602d25a539846355750073249eccf3dc`
was not found through GitHub (422). Earlier main evidence stays intact.
The restored baseline is a clean, independent clone.

## Recovered fixed inputs and tools

- Renovate source revision `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`,
  original source archive SHA256 `bef5ec52209c2b47529063225aa64fb77cc768d61cc178d301be64a952a3556f`, verified.
- Node 24.22.3 archive SHA256
  `4f2b175a6d53a5c617a80dba2676238a0688cef28c6da4eba35c7d844e66fcfb`,
  executable SHA256
  `a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01`,
  both exactly match prior records. pnpm 11.29.1 restored with registry
  package integrity; the first credential-free npm attempt failed DNS.
  The reference lock preparation is separately in progress, not passed.
- Official Rust 1.101.0 archive SHA256
  `1ca5a637c974ee38f38baf6d2bc697d87dc9c221579982d00b44a179f67a8858`
  verified against official checksum, local isolated installation, Rust,
  Cargo, Clippy, rustfmt version verified. Existing Cargo.lock fetch completed.
- mold 3.1.0 official release archive SHA256
  `9254744b9abdc64614d3a1fdd9b651344f5e41d2519e1a17dc41ff65a37bd76d`
  verified against release metadata; the restored version was checked.
- Public corpus existing immutable 63 files (1,206,067 bytes) restored and
  all original hashes checked. No public project code was run.
- Go 1.27.5 original archive 70,771,336 bytes and original member
  SHA256 `309fc42328fbde1e2e57f9f464c0114f7c2a87cd9096c054ea7fb258894168c9`
  restored, exact tool version verified independently.

## Recovery in progress

Repin the existing public/pure source comparison inputs; the earlier
unpublished source metadata result, source-only drafts, and native results
are not credited until the reconstructed candidate's actual validation.
The earlier verified, but lost, C 69-member presentation, E successive Go
fanout, Perf RubyGems, and A Poetry scope are kept distinct from new
source/native checks. E's new successive source observation independently
matched its old capture SHA256
`771145960a07954b1d45c4b47e2ce7ff538388ef3dcff232a75f7160c3fbaf90`.
The new selective source observation is separate.

Normal merge eligibility continues to require verified exact changes, ordinary
local validation, no new actual failures and no policy changes. Final
acceptance conditions remain unchanged. Previously stopped investigations,
external human-only requirements, and unavailable mandatory gates are not
retried or represented as completed.

### 04:39 UTC update

The initial pnpm preparation became stalled with no downloaded packages and
was stopped (exit 130). Retaining the existing standard Node proxy/CA
environment restored ordinary HTTPS without relaxing certificate validation.
The unchanged frozen production-only pnpm install (no optional dependencies,
no lifecycle scripts) completed in 18.4s; all 1255 lockfile supply-chain
policy checks passed. The original pinned emojibase data digest and generated
imports were checked. No project code or worker was executed.

Clean restored main, exact source tree, official Rust 1.101.0,
mold 3.1.0, locked offline release and jobs=1 passed in 11m30s. New
executable SHA256
`60ac072f0b217babe035021d09309e2dc5411e32cb188e4798c39ed5fa80c443`
and gzip SHA256
`33aea6d4532deb6343c4cdb17dfbdb9793dc417552b334ce0e7810afaa69ea1b`;
independent decompression `cmp` passed before the dedicated compiler
output cleanup (384.1MiB). This is a newly rebuilt same-source baseline,
not a recovered original executable; its digest differs from the lost
binary `456be312614fc020999454ba88802e34761427363f415cfb71b1045d954e0698`.
It provides an independently built local baseline for future ordinary
semantic comparisons, not a byte-identical replacement for the old archive.
