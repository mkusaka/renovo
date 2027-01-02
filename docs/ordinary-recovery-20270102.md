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

### Fixed source checkpoint and prior main evidence

The source-only remote recovery checkpoint
[40cbc358](https://github.com/mkusaka/renovo/commit/40cbc35851a5c286863dd179348c5a75992aaeea226e1c63a4d1e63ff76fa3f4)
contains exactly 19 changed docs/fixtures/scripts (local tree
`a2d376b05ef487c576448b6069b9a4980dbd3d4dd585e228b95332343a73dd5a`).
It preserves ordinary fixed C 69-branch presentation, E successive/selective
Go fanout captures, Perf RubyGems and Puppet Forge captures, and A Poetry
capture, plus recovery notes. No production source or compiled tests are
included in that checkpoint; it is not a claim of native verification.
The new static PR body source scope failed its old common-body equality
and is omitted. It remains held, with no guard relaxation.

Prior main dfe853be retains the old exact 133-stage ordinary comparison and
142 independently hashed log members at
[archive](ordinary-reference-evidence/independent-31d0013f-full-ordinary-logs.tar.gz)
and [manifest](ordinary-reference-evidence/independent-31d0013f-full-ordinary-logs.json).
Archive SHA256
`41c00cb6ce7b07700259db9816203343a29e29794d6fadf9d274e9fe65300020`
was rechecked from the restored main. These are historical evidence for the
old exact run, not an assertion of equivalent coverage of the reconstituted
candidate.

Existing automated main results: CI352 and Preview117 succeeded; Reference128
verify and coverage succeeded, with lines 87,505/96,081 (91.07%),
functions 8,003/8,660 (92.41%), regions 103,773/118,763 (87.38%), on
unchanged thresholds 85/85/80. The overall Reference remains failed at the
existing uv namespace-unavailable comparison. No stopped investigation or
unavailable gate was rerun.

### Recovery first main fast-forward

After a prolonged queued-only CI355
([run 53250967867](https://github.com/mkusaka/renovo/actions/runs/53250967867)),
ordinary Go fanout candidate
`53906dfac095cf0fa2621581ee5b6b509a80d01958204462b77cda8b3de3ccfa`
was fast-forwarded from dfe853be with the user's approved changed-scope
local verification condition. It is a normal non-forced update, 1 ahead and
0 behind, 20 changed files and only
`src/lockfile/go_sums/mvs/fanout.rs` in production; no Cargo or workflow
changes. Exact local source tree `5ee7260493967244cfdcd3df012e16caa2647825fea5dccf1d4004620027ca4d`
was observed in fresh ordinary Rust MVS 16/16 and prior Go 32/32, strict
lib/bin Clippy/debug, 8 new exact fixed/actual transactions and 16 older
replays, both Git formats. Registration syntax and generated capability
ledger 3/3 passed. CI355 was still queued at the update, not counted as
passed. Remote main was independently re-compared 0/0 identical after
the FF. Full new combined replay and hosted CI remain separate pending
evidence; mandatory final gates are unchanged.

Separate ordinary verified candidate chains were preserved: Go+RubyGems
`1e85a8e67845454beecf2f066912f20b9a69d7b656a4175337fd81923ada23b8`,
and Go+RubyGems+Puppet
`41b9165ca4e4872de834e207b2d0db4c0e527186b27c94d02ba8fb48de64d540`.
Their component native checks passed independently. Combined candidate
verification and hosted results have not yet been claimed.

A second normal FF followed while CI356
([run 53251820573](https://github.com/mkusaka/renovo/actions/runs/53251820573))
remained prolonged queued-only:
`53906dfac095cf0fa2621581ee5b6b509a80d01958204462b77cda8b3de3ccfa`
to `1e85a8e67845454beecf2f066912f20b9a69d7b656a4175337fd81923ada23b8`.
The remote comparison was1 ahead/0 behind and only the expected RubyGems
8 production files, normal test/evidence/registration (19 files total).
No workflow/Cargo changes. The exact `git diff -- src tests` bytes of the
independently verified standalone Ruby candidate and this cumulative
candidate relative to the already integrated Go candidate both had SHA256
`c17309ce982b6cbd99530bc62663fa1482b3bfc304ce6f331ca8e3dc709dbb61`.
Ruby fresh 144/144 selected ordinary tests, strict all-target Clippy/debug,
12 source cases, 8 edits, 12 fresh checks, 36 prior-wire pairs and 199
adjacent regression pairs were observed. CI356 was not started/completed at
the FF; remote main independently compared identical. New combined whole
wrapper and mandatory existing final gates remain separate.

Third recovered ordinary FF:
`1e85a8e67845454beecf2f066912f20b9a69d7b656a4175337fd81923ada23b8`
to `41b9165ca4e4872de834e207b2d0db4c0e527186b27c94d02ba8fb48de64d540`.
CI357 [run 53252526698](https://github.com/mkusaka/renovo/actions/runs/53252526698)
was prolonged queued-only at the update. Independent exact Puppet Forge
coverage: 32/32 selected tests, strict all-target Clippy/debug, 6 fixed source
cases/4 literal edits/6 fresh, 19 legacy pairs plus 68 Ruby regression pairs.
Standalone verified source/tests diff and cumulative main changed diff both
SHA256 `c924685dbba25eab30f1b70730edf61fcae4c0f5d09e508620c2bcf60879e2b3`.
The FF was 1 ahead/0 behind, 19 changed files and only expected 8 production
files; no workflow/Cargo changes. The updated main independently compared
0/0. Hosted pending, full combined replay and final mandatory gates separate.

Fourth recovered ordinary FF:
`41b9165ca4e4872de834e207b2d0db4c0e527186b27c94d02ba8fb48de64d540`
to `e583671537003627902fe1afe306f46e2d1fc21379dcebd370c3eb76344f302a`.
CI361 [run 53254225023](https://github.com/mkusaka/renovo/actions/runs/53254225023)
was prolonged queued-only. Ordinary C recovered prior 3e3533 and presentation
d307 exactly, 59/59 selected tests, strict Clippy/debug, independent 6/6
69 groups/155 members, held 10/13 and old wire unchanged.
Standalone and cumulative src/tests diff SHA256
`2cf865fec72a99d787dc6575e992434d77bd3da6e4e12be2e561dc5cad47f264`
matched. A combined exact direct C and all-target strict lint also passed.
FF 1 ahead/0 behind, 18 files/5 expected source files, no workflow or Cargo
changes, nonforced, updated main independently identical. New full-body
static source remains held; existing hosted/final gates not claimed passed.

The first whole integration attempt observed 46 successful ordinary
stages and stopped at the next presentation source comparison: the
reconstructed verify-mode harness passed bytes to a JSON comparator,
raising TypeError. The initial error log is preserved
([raw](ordinary-reference-evidence/recovered-8ac9031f-targeted/first-presentation-verify-error.log),
SHA256 `d2d23fa29c55e53f18e14c01dc43c1ca6d8954fea1fc07514d0526864bbfddba`).
Only the source verifier was corrected to check raw byte equality and
the same independently observed SHA d307de8e. The corrected actual source
comparison passed 79/168 and known69/155, held10/13, zero external
operations ([raw](ordinary-reference-evidence/recovered-8ac9031f-targeted/corrected-presentation-verify.log)).
Production tree remained
`2b4a6574b7a9a9544706a456079fd4c0141a7d9127135b0b8cb1b390009dc7a7`
and the previously compiled release digest was verified unchanged.
Full retained ordinary replay is rerunning from its first stage, rather
than counting the interrupted attempt as a pass.

### Full ordinary recovery integration completed

The corrected exact combined checkout
`62a67d93ab23c73751cb22e07672c0d2b2018c89f539df57ae5dbe95ee90a660`
retained production tree
`2b4a6574b7a9a9544706a456079fd4c0141a7d9127135b0b8cb1b390009dc7a7`.
Fresh targeted native 31/31, strict all-target/all-features Clippy, fmt and
doc pass were followed by official release 10m06s. The corrected whole
ordinary fixed comparison started again at the first stage, reached all
**145** stages, and exited 0; the same exact current binary and the
newly rebuilt pre-recovery main baseline were unchanged through the replay.
No stage was removed, skipped or counted from the failed initial attempt.

The initial 46 successful stages and the 47th harness TypeError, the
full corrected 145 stages, targeted tests/lint/release, and independent
source recovery logs are preserved as **205 individually checked raw log
members**: [raw archive](ordinary-reference-evidence/recovered-62a67d93-full-ordinary-logs.tar.gz),
[per-member manifest](ordinary-reference-evidence/recovered-62a67d93-full-ordinary-logs.json).
Archive SHA256
`698bedc12dcac5c0c7c567088aec0ae06f927d00d3a4ac8ba7770eea161d12fb`,
93,321 bytes; independent decompression and every member's bytes/SHA matched.
Current release gzip digest 4f8693ae… and restored binary digest eb6b52ee…
unchanged after the replay; previous baseline 60ac072f… unchanged.
This is new actual integrated evidence, separate from the historical 133
stage run and its retained 142 logs, and does not claim final full upstream
parity, actual publication, stopped investigations or the existing UV hold.
