# Reference portability repair

The fifth-continuation main source, `dec3952b87329165a1797f43305807dd8c510a98feb404c8ff00ad348aae3eb3`,
had a green [CI #220](https://github.com/mkusaka/renovo/actions/runs/52991665526).
Its separately executed native/Reference gates exposed two actual failures:

* [Native candidate #77, ARM64](https://github.com/mkusaka/renovo/actions/runs/52991665671/job/164075517739):
  Nextest stopped after 1,098 passes, one failure, 573 unrun tests and
  34 skips. The unsupported Pip hash-set branch command exits before reading
  stdin. Writing the 9,369-byte request into its pipe can therefore produce
  BrokenPipe. This was reproduced independently with both exact optimized
  fifth- and sixth-continuation binaries. The test now supplies no input for
  the deliberately unavailable command and asserts exact exit code 1, empty
  stdout, exact usage diagnostic and an unchanged directory; real verify
  calls retain strict complete-input writes. The specific Rust test target
  passed 4/4 on official Rust 1.101.0 x86-64, and focused all-feature Clippy
  with warnings denied passed. This is not a substitute for the new ARM64 run.
* [Reference #81](https://github.com/mkusaka/renovo/actions/runs/52991665845):
  verify, coverage and fuzz succeeded; compare had exactly one failing
  stage, `ecosystem_literal_more_oracle.py`, phase 1 case 22 (the first
  Maven upstream fixture). Its hosted public replay passed 27/27. The fixed
  upstream source mock supplied only the list of versions, but the actual
  Maven postprocessor downloads each release POM even in this ordinary
  lookup. Thus a fictional coordinate was not hermetic. The actual
  `MavenDatasource.postprocessRelease` and HTTP response classification
  remain in use: only its HTTP input is now a bounded process-local fixture
  for the expected POM URLs, with unexpected requests or unobserved positive
  probes rejected. No external Maven request was used to investigate this.
  Exact upstream revision `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`,
  Node 24.22.3: the approved POM 200 retains the two expected candidates;
  404 removes both; 403 retains both. These controls demonstrate the actual
  source's sensitivity to the omitted HTTP observation, not an assertion
  that the hosted failure log recorded its external HTTP status. All 54
  original upstream cases, three POM controls and 104 native comparisons
  passed on each exact fifth/sixth optimized binary as applicable. The
  source fixture's expected candidates, version rules and native behavior
  did not change.

This repair deliberately modifies tests and comparison scripts, not
production Rust, manifests, lockfiles, release or publication authority.
The next actual hosted ARM64 and Reference results must confirm the repair;
queued work and local evidence are not represented as hosted passes.

## Direct hosted repair confirmation

On repaired main `0a020ec5…`, all three independent hosted runs completed
successfully: CI #221, native Candidate #78 (x86-64 and ARM64) and
Reference #82, including actual Maven 54 original source cases, three
POM controls, 104 native comparisons and public replay 27/27.
The previously failing ARM64 Pip canonical case explicitly passed, as did
the complete 1,672 Nextest tests (34 environment skips), 843 Python
tests and actual native interrupted replacement/recovery on ARM64.
This directly resolves both earlier failures rather than waiving either.
The sixth continuation candidate #222 then completed its actual test
job with 1,712/1,712 Nextest tests and 848 Python tests, and was
fast-forwarded normally to main `ba91267d26f77b20c57ec134183130026c13e1dbb3ff8e28d41663306bb94360`
with matching readback at 16:11 UTC. Its main workflows are separate
from the earlier candidate green, as are manual sign/review/publish
steps not authorized in this task. See [actual recovery records](recovery.md).

### Exact Elm local-name versus registry-name matcher repair

The exact current Hex/Julia-source main
`df37e5c2cdc7ec72562833546595ce4d656042e03759c71ff5ca5736a96b122f`
[Reference #90 compare](https://github.com/mkusaka/renovo/actions/runs/53003377767/job/164115007430)
actually failed (`matcher_oracle.py`, exit1), even though all later
comparisons completed and final public replay was **27/27, failures={}**.
The independent native architecture candidate jobs and CI/SCM passed;
verify/coverage/fuzz passed within Reference. The matcher failure is not
an unrun/canceled job, and the entire Reference compare must not be
regarded as green until this exact repair independently passes it.

The actual pinned f9ee source `lib/modules/manager/elm/extract.ts`
SHA-256 `bdf2e1cb3534037aee96831c4d28123c75dfa17a125b64cb28a280fe0c7b466c`
returns the local `depName: 'elm'` and registry `packageName:
'elm/compiler'` for `elm-version`. Actual `fetch.ts` SHA-256
`a180d971cec3b11c9398353562c3764ed2e143897b7a546b802748f5709cae4a`
checks `ignoreDeps.includes(depName)`, not the registry package name.
The previous matcher compared native `extract`'s registry `name`
(`elm/compiler`) as though it were the upstream local depName, and
thus expected the compiler to disappear under `ignoreDeps:['elm/compiler']`.
Native already correctly resolves `sections.dep_name` before ignore
and retains registry identity for release lookup. No production
planner/alias rule is modified to satisfy the faulty oracle.

The exact same script (prior SHA-256
`3a9348893bbdd37313731be8cdd4d4f4e788f4bd79d00f2e001e641639095d1c`)
reproduced exit1 locally with the pinned Node24.22.3 and native debug
planner/extraction binary
`29b4346bb353fc1d3774dc94f145e3169841ee2743bcae3bf9bc28311d7ece9c`
(the tested native Hex source with matching planner/provider logic).
Eleven preset comparisons passed; scoped status then failed in scope1
with extra Elm, no other manager differences. Actual original six
scoped counts `[39,38,38,39,40,40]`, native before repair
`[39,39,38,39,40,40]`; native extraction still had all123 rows, exact
117 shared scopes, and no warnings. The one previous extra was the
registry-name ignore case; native enabled/default Elm presence in
scopes4/5 was correct. No old binary lacking Elm is promoted as
comparable to this new fixture.

The narrow script fix independently invokes the actual pinned Elm
`extractPackageFile` on the exact existing `elm.json`, requires the
local/registry names, fixture path, datasource, current value and
version depType to agree, and keeps the registry key for native lookup.
The common scoped oracle selects local Elm `ignoreDeps:['elm']`, and
adds two separate independent pinned source/config and actual native
controls: `elm` suppresses the update, `elm/compiler` does **not**.
The retained native case must emit the exact unchanged registry identity
and expected next version; the held case must contain zero groups.
The existing 117×6 scoped manager decisions, original fixtures,
selector/path/label, preset and value controls remain required. The
source-only oracle models the actual fetch ignore check on extracted
local names without executing network lookup. The existing capture
and opaque failure output policy, CI action pins and production source
remain unchanged.

Actual repaired script SHA-256
`10adcb9a0021d6fcf878501d3017e3b70670bdb78870e5c7b820be1b67f8943b`;
fixed Node executable SHA-256
`a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01`.
The same native debug binary, fixed prepared pinned source and full
unchanged matcher stages then **exit0, 26 seconds** locally:
11 manager presets, **702** scoped manager decisions and **2** added
local/registry controls, 108 value decisions, 1,902 file-filter
checks, 3,552 rule decisions and five labels all matched. Matcher
unit tests7/7 passed with the same Node, including negative controls
that detect either direction being incorrectly kept/held.
[Actual replay stdout](recovery-evidence/df37e5c2-matcher-fixed.txt)
SHA-256 `cb8b9cbe616f79fbc31e57adaad3eb2cf36e894fbd9d9e4f767e59c5d371aadf`;
stderr empty. This is directly reproduced/locally fixed exact failure
with a script-only repair, not yet a claim of the next hosted result.
