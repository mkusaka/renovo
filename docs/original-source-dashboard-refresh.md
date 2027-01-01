# Original ordinary dashboard refresh

Status: ordinary refresh implementation verified against seven actual fixed
source parser/carry cases and independent native CLI cases, with 23 frozen
ordinary regressions and strict Clippy passed.

The fixed source revision is
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`. The existing independently
verified three ordinary source dashboard bodies are the scope:
common ESLint, common Pi, and the separate historical ESLint closed branch.
Raw body fixture SHA-256
`6c7ca0dc214a643e2fa5764a3568bafed29709e462c91eeb524ed010f5d0490d`.

In the pinned source ordinary issue-refresh path, equal generated and
cached issue body returns unchanged before a fresh read. Otherwise the
fresh checked branch selections are parsed; branches already selected
in the cached body are removed, so only new selections are carried. Bulk
rate-limited, awaiting schedule, and pending-approval selections expand
their unmarked matching branches, in that source order. Rebase-all-open
is a separate source flag, not carried as individual branch checkboxes
by the refresh path. The registered optional native refresh checks the
complete exact previous ordinary body and fixed source roster, single
observed same-number issue identity and raw body hashes. It recreates only
the current exact ordinary body with newly selected matching markers;
unknown/incomplete ordinary scope returns hold. Existing normal lifecycle
decisions and prior dashboard empty/update/hold do not change. No
checkbox is an authorization; no real issue read/edit, branch/PR operation,
or source project is invoked.

Seven fixed normal cases: equal cached body no-op, new open-branch
selection, previous processed selection not carried, exact historical
closed branch newly selected, historical rate-limited bulk expansion,
Pi approval and schedule selections, and rebase-all-open flag not
carried. All use prior measured ordinary body bytes, synthetic cached and
fresh observations and explicitly fixed expected ordinary output.
Raw new fixture SHA-256
`f3e852805c8ca16fbff89811b727c7aa4612536301d4d5b091feac905db75b98`.
The independent source comparison will evaluate only exact SHA-bound
source parser and ordinary checkbox carry loop text, not a provider or
the whole issue worker. Source-only existing fixture and source hashes
checked; actual comparison is pending assigned runtime.

## Actual verification

Exact production source
`f839f2b9dc04aa628721b335d04363d4f5d2fa45ef417ae4a8c26511845ed68a`.
The independently executed fixed ordinary pure source parser/carry fragment
matched all 7/7 normal cases on first run; independent native CLI comparison
also 7/7, including unchanged old ordinary body and dashboard output. Exact
targeted ordinary integration run: 23/23 passed, zero skipped, one existing
slow whole-roster test. Strict Clippy lib/bin/ordinary integration test and
same source CLI build passed. Saved verified native CLI SHA-256
`1f20bd7ca11e765ee234c5051b2ad56a3e69ae754c990b7c29ca372d2ad58bda`.
The only source operation was the fixed pure ordinary function text;
zero actual issue reads/writes, external operations or authorization.
