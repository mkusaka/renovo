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

### Actual hosted repair confirmation

The script-only repair was published at exact
`0574f981d362109074ec4a457bae5fb44b31e6e80895eb573b23a827298569d8`.
The prior Reference #90 failure was a genuine run failure. The next
main [Reference #91](https://github.com/mkusaka/renovo/actions/runs/53006136489)
actually completed with compare, verify, coverage and fuzz **success**
(external upstream job conditionally skipped). Compare job 164124182963
executed the complete affected matcher at 17:22:26 UTC: 11 presets,
702 scopes, two opposite local/registry Elm identity controls, 108
current values, 1,902 file filters, 3,552 package rules and five labels
matched. Maven also executed 54 upstream cases including three POM
controls, 104 native cases. Final public replay at
17:29:21.9515565 UTC was 27/27, failures={} with optimized native SHA-256
`24434f956d947391a4d29079d591481860bef066720473e09d081ccc3f2a1089`
and exact action-history helper
`ec1e2ed10fbdac68a02f27184fe7cf8cad4258ed22b3320c838e134ee716f793`.
These two hashes are the same actual public binaries as #90, not
just new locally named artifacts. The complete compare is actually green.

Actual verify observed 22 independent SMT models, 271 proved queries
and 154 satisfiable controls; 25 successful Kani harness runs, Verus
14 verified/0 errors, and the three Miri tests in three configurations.
This neither proves the entire Rust implementation nor converts model
proofs into production-source proofs. Coverage: lines 56,264/62,422
(90.13%), functions 5,244/5,715 (91.76%), regions 70,290/80,140 (87.71%),
above configured thresholds. Fuzz actual runs: 305,898; 918,339;
363,194 iterations, each 91 seconds. These are bounded observed runs,
not an exhaustive security assurance.

Repair branch [CI #244](https://github.com/mkusaka/renovo/actions/runs/53006100693)
and main [CI #245](https://github.com/mkusaka/renovo/actions/runs/53006136466)
both actually passed 1,757 Rust tests with 34 documented skips and
854 Python tests. Native x64 packaged rollback also passed: interrupted
exit72, wrong digest refused, restored prior installation, no retry rename,
source unchanged, peer recovery two directions (125 edits/88 pages each).
They emitted identical archive SHA-256
`2a9ccc3fc94fef8fce0691146b5f44977180245159d0094c2a83b3a73c394d48`,
binary SHA-256
`8e7a90ebb2b21c1a8e06ba7f930742a63fc01e598fb240a4584f4dde0983859d`,
and SBOM SHA-256
`1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`.
The script-only repair did not trigger a new native matrix workflow
under its path filter; the prior df37 exact native architecture jobs
were actually green and the repair does not alter production Rust.
The following workflow-policy-only branch [CI #246](https://github.com/mkusaka/renovo/actions/runs/53006967862)
also emitted the identical three digests and recovery state, 1,757/34
Rust and 856 Python tests. The latter is a separate candidate result,
not evidence for later feature trees or native ARM re-execution.

[Selected exact actual hosted log lines](recovery-evidence/0574f981-hosted-matcher-repair.json)
retain timestamps and job IDs; full logs remain at the linked runs.

### Public local branch replay after known Node-owner verification

Retained hosted urgent main `9b41a4166c31ca91b1662f06dc6a6a44f530936490a5e110858325ce5a8cab16`
Reference #108 / job 164191129935 was an actual failure, not an infrastructure
skip: public replay stages 25 `branches_sha1` and 26 `branches_sha256` exited 1.
The exact urgent source `1a8441e2420c9300f6831faf98da997ec1ff3fb440c397d78c7e80f18881c3e4`
immutable binary SHA-256 `3da449530275d70590e54586c268c7320f00410cddd740dbaca2fb11334f8c10`
reproduced the old local branch comparison failure for ESLint, MCP Shell Server
and Pi. The other six public snapshots passed the same branch comparator.

The intentional new contract keeps manifest-only proposals and local branches
but prohibits generic stage-check and restore while an existing known sibling
lock remains unchanged. The fixture roster independently pins exact lock name
and group count: ESLint `yarn.lock` 14, MCP Shell Server `pnpm-lock.yaml` 12
(and four separate workflow branch positives), Pi `pnpm-lock.yaml` 6. The
replay still verifies every original plan/patch/branch count, exact child tree,
committed patch bytes, unchanged base and lock blob, idempotent branch retry,
conditional ref deletion, worktree/index immutability and local-only refs. Pending
branches require the exact stage refusal with no mutation, actual conditional
withdrawal (contested first pending), exact restore refusal with no recovery-ref
mutation, conflicting retry refusal, and CAS cleanup by the fixture itself --
never a simulated successful restoration. Independent stageable branches retain
all prior adversarial ref race, symbolic, dual-ref and restoration controls.
The fixture scope is the digest-pinned root manifest and two lock formats, not
an alternative implementation of the full workspace ownership algorithm.
Focused Python comparator tests include false acceptances, diagnostic drift,
ref mutation, wrong ownership and count; verification of real paired artifacts
remains a distinct existing gate.

Actual isolated rerun against the pinned binary and Git 2.56.1: all nine public
snapshots passed for each of SHA-1 and SHA-256; 32 pending stage/restore holds
per format, plus the four independent MCP Shell Server workflow branches and
three Go toolchain branches with successful local stage/restore. Focused
Python tests 15/15 passed; full Reference was not rerun in this local repair.

### Actual repaired-chain hosted gates (subsequent source snapshots)

Following the exact matcher repair and concurrency change, independent
reparented candidate workflows were observed terminal success, not
credited from the older pre-repair branches. The long workflow
retention and pending coalescing observations remain separately in
[long CI concurrency](long-ci-concurrency.md).

| Exact feature SHA prefix | Actual candidate CI | Rust passed/skipped | Python |
|---|---|---:|---:|
| cf04390 artifact recovery | [#248](https://github.com/mkusaka/renovo/actions/runs/53008721668) | 1763/34 | 856 |
| 77bfc97 replacement | [#249](https://github.com/mkusaka/renovo/actions/runs/53008790339) | 1765/34 | 856 |
| 60e4e25 Julia | [#251](https://github.com/mkusaka/renovo/actions/runs/53010545019) | 1769/34 | 856 |
| b3a6300 proof/evidence | [#253](https://github.com/mkusaka/renovo/actions/runs/53010804369) | 1769/34 | 867 |
| dbcb594 Pip/Terraform | [#255](https://github.com/mkusaka/renovo/actions/runs/53012180947) | 1778/34 | 867 |
| 65cb890 Pi Action | [#257](https://github.com/mkusaka/renovo/actions/runs/53012734052) | 1779/34 | 867 |
| 75930f9 PVP | [#259](https://github.com/mkusaka/renovo/actions/runs/53013806825) | 1781/34 | 867 |

Each actual branch CI job also reported real x86-64 preview package
identity (archive/binary/SBOM full SHA-256 in raw evidence), interrupted
exit72, refused wrong digest, restored previous installation, original
source unchanged, no retry rename. GitHub branch SCM condition was
skipped as designed; this is not an actual remote publication.
Julia [native #90](https://github.com/mkusaka/renovo/actions/runs/53012168451)
then actual x64/ARM both 1769/34 +856 Python with packaged recovery;
Pip/Terraform [native #91](https://github.com/mkusaka/renovo/actions/runs/53013803302)
actual both 1778/34 +867 Python with same recovery invariants.
Architecture-specific archive/binary identities are recorded separately
(not compared between unlike arch); common SBOM recorded by each.

The exact repaired b3a actual [Reference #96](https://github.com/mkusaka/renovo/actions/runs/53012720890)
retained through dbcb and Action main updates to terminal full success.
Compare job164148002827 completed 18:15:51.9450992 UTC, final 27/27
public stages, failures={}, optimized binary
`3934df13f384846f0678ae1bebf8bdc4286e9cc170c4923c654eb1000c44296f`,
helper `67573d00a8cada1104be5f4a9a176eaf7060eb3c015396c4bf7700703bf1c18b`,
actual repaired matcher702 +2 and Maven54/POM3/native104.
Verify actual 25 independent models (344 UNSAT proved,190 SAT
controls), 29 successful Kani harnesses, Verus14/0, Miri3x3.
Coverage lines57142/63758 (89.62%), functions5347/5857 (91.29%),
regions71269/81646 (87.29%); fuzz310028/895273/365146 iterations,
each 91s. These are exact-snapshot bounded observations, not proof of
all features or newer proof registrations. No signature/attestation
or production deployment inferred. Newer main/candidates require their
own applicable gates; cancelled/pending are not passes.

[Selected exact terminal job lines with full commits/runs/artifact digests](recovery-evidence/repaired-chain-hosted-gates.json).

The later exact Action main `65cb8901009508420e6532cb794f5ee217162ef0f48ac9a208532e48140f2d54`
[Reference #98](https://github.com/mkusaka/renovo/actions/runs/53014703417)
also reached terminal compare/verify/fuzz/coverage **success** despite
multiple intermediate main updates. Its actual final public report
at 18:35:11.2533278 UTC has 27/27 stages, failures={}, binary
`1927c9c4838ee01f7b78353c8a73feb19d8f8b4cc561ddcb1afcdc877a20c66b`,
helper `6abef90393ac5a01a850ec242f4c00147d83a979d70d7da1593ad28ec56d80f8`.
Verify again reports 25 independent models (344 proof obligations and
190 witness controls), 29 successful Kani harnesses, Verus14/0 and
Miri3x3. Coverage lines57616/64755 (88.98%), functions5397/5963
(90.51%), regions71866/82839 (86.75%), each above its mandatory minimum.
Fuzz314983/968806/376419 iterations, each bounded to 91s. This result
precedes later direct source proof registrations and is not transferred
to them.

The exact PVP main
`75930f90b216d586ed0038eae3f32b1f25dd15e056b6fa1991faf5f564f325a5`
[native #93](https://github.com/mkusaka/renovo/actions/runs/53015382665)
was observed both architectures terminal successful by 18:35:35 UTC,
each 1781 Rust tests +34 skips, Python867, real packaged recovery with
interrupt exit72, refused wrong digest, restored prior installation,
without renaming an idempotent retry or modifying source. Both actual
architecture-specific archive/binary identities, common SBOM and
mixed-report digests are in the linked raw evidence. Protected
attest/review/verify/pair were conditionally skipped; no published
or signed release asserted.

Further repaired-chain branch gates independently completed actual:

| Exact feature SHA prefix | Actual candidate CI | Rust passed/skipped | Python |
|---|---|---:|---:|
| fd24d06 reviewed-stage proof | [#261](https://github.com/mkusaka/renovo/actions/runs/53014709451) | 1781/34 | 867 |
| 5811ee6 workspace/Pip recovery | [#263](https://github.com/mkusaka/renovo/actions/runs/53015386677) | 1783/34 | 867 |
| 155e939 metadata | [#265](https://github.com/mkusaka/renovo/actions/runs/53016458912) | 1785/34 | 867 |
| 80bf7cc Gradle | [#267](https://github.com/mkusaka/renovo/actions/runs/53017169219) | 1786/34 | 867 |

All four have actual independently emitted package SHA identities
and x86-64 interrupted package recovery invariants. Branch
SCM-observation skipped as expected, not actual publication. Each
candidate success is bound to the full exact SHA in the attached
raw evidence.

The exact workspace/Pip main 5811ee6 then actual both x64 and ARM
[native #95](https://github.com/mkusaka/renovo/actions/runs/53017165451)
also reached terminal success after the metadata main update.
Both architecture jobs independently passed all 1,783 Rust tests
+34 skips and 867 Python, then actual native packaged crash
(exit72) recovery/incorrect digest refusal/restore prior/no
idempotent retry rename/source unchanged. Architecture-specific
actual artifact/binary identities and same SBOM and mixed-report
digests recorded in [selected raw evidence](recovery-evidence/repaired-chain-hosted-gates.json).
No signing, actual deployment or external authorization inferred.

The reviewed proof/evidence group exact latest
`19baa52fceeac439e48c8c6cd3104a7cb173a088c4b0e31d59dff1c432e97332`
[CI #269](https://github.com/mkusaka/renovo/actions/runs/53018485073)
also actually passed 1786 Rust +34 skips and 873 Python. As expected
for a grouped four-commit evidence-only source change, its preview
archive, binary and SBOM identities exactly equal the previous
Gradle candidate #267. The grouped gate verifies this exact latest
group state; it does not imply every intermediate proof-only
commit ran independently nor that the long Reference workflow
already passed. Actual normal main FF retained all four history
commits at 18:51:36.610 UTC. Release catalog
`a7a140c8840af2311941c813bf051fa958b395723b5cc289c693f1ec8275927d`
[CI #271](https://github.com/mkusaka/renovo/actions/runs/53019420972)
independently passed 1789 Rust +34 skip and 873 Python, actual
separate package/recovery; full hash logs retained.

The older workspace/Pip main
`5811ee6acfe5928f85415a4faae87a53e0bb3ef2251654d6005ca35a11868b12`
[Reference #101](https://github.com/mkusaka/renovo/actions/runs/53017165461)
then reached actual terminal full success (18:55:52 UTC observation)
after further main advances. Actual final report18:55:16.7353235
UTC, 27/27 public stages, failures={}, native SHA
`2bf21823234d7b6095986c1179c0c57ae7954763aa1fe718b56194fe3feffb00`,
helper `8a2d6a8f236c0bfe9a869c842171a23196185eb7462ab1582103a97aa86c2b50`.
Actual verify25 models /344 proof obligations /190 controls,
31 successful Kani harnesses, Verus14/0, Miri3x3. Coverage
57945/65370 lines88.64%, 5435/6031 functions90.12%,
72257/83570 regions86.46%, all above thresholds; bounded fuzz
482435/1568424/504273 iterations each 91s. All newer model/Verus
registrations are separate until their actual hosted exact source.

The intermediate metadata main
`155e939321bbbeb29212857e8796b2b74b95cad95493485b73218bf3cc3451dc`
[native #96](https://github.com/mkusaka/renovo/actions/runs/53018479802)
also both arches independently actual success (1785 Rust+34,
Python867, exact interrupted package exit72/refusal/restore/no
retry rename/source unchanged). These are older exact SHA test
and recovery results retained across later main updates. The
conditional protected review/attestation gates were skipped,
and no production authorization, signed or deployed release
is claimed. [Exact selected actual rows](recovery-evidence/repaired-chain-hosted-gates.json).

Conan exact `c8115d60674898bf912ea951c97bb61cf7d65fb316f05a8d6d986822fadd72da`
[CI #273](https://github.com/mkusaka/renovo/actions/runs/53020335846)
passed 1793 Rust +34 skips and 873 Python; the grouped latest
evidence-only `436ac9431b0f496c95b6099743e28a289240b49c45f0e2cb96cbe85758b30c35`
[CI #275](https://github.com/mkusaka/renovo/actions/runs/53021061771)
independently passed 1793 Rust +34 skips and 881 Python. Both
produced the same archive, binary and SBOM digest and actual
interrupted package exit72/refusal/restoration/idempotent retry/
source unchanged. Exact main readbacks 19:13:37.372Z and
19:13:41.910Z respectively; the grouped five-commit history is
retained and only the exact latest group has this hosted gate.

Older `19baa52fceeac439e48c8c6cd3104a7cb173a088c4b0e31d59dff1c432e97332`
[Reference #104](https://github.com/mkusaka/renovo/actions/runs/53020331360)
was actually all green: 27 public stages, failures={}, optimized
binary b6f58427… and helper 5cd839ab… (full digests in evidence).
Verify 26 independent models, 360 obligations/200 controls,
34 successful Kani harnesses, Verus14/0 and Miri3x3. Coverage
88.30% lines, 89.83% functions, 86.20% regions, above minima.
Fuzz216704/741359/275605 iterations each91s. Gradle native97
both architectures independently successful, 1786+34 and Python867.
Release catalog native98 both successful, 1789+34 and Python873,
with actual packaged recovery. Signed/deployed release not inferred.

[Exact selected hosted rows](recovery-evidence/repaired-chain-hosted-gates.json)
preserve all results source-bound, not transferred to later commits.

Older release catalog exact a7a140c8
[Reference #105](https://github.com/mkusaka/renovo/actions/runs/53021058710)
actually completed all compare/verify/coverage/fuzz successfully
after two further main updates. Public 27/27 and failures={},
optimized binary e680f2f6… / helper af6eddf3… (full identities
in raw). Actual 26 models 360/200, 34 successful Kani, Verus14/0,
Miri3x3; coverage87.83/89.29/85.83% and bounded fuzz
391988/1316781/442514 iterations ×91s. Conan exact c8115d60 also
[native #99](https://github.com/mkusaka/renovo/actions/runs/53023411435)
both actual architecture gates successful, each1793 Rust +34 documented
skips/873 Python, actual interrupted package recovery, wrong pin
refusal, restored, unchanged source, no retry rename. Protected
attest/review/verify/pair conditionally skipped. No actual deployment
or signature asserted.

[Exact retained selected rows](recovery-evidence/repaired-chain-hosted-gates.json).

The grouped 436ac943 exact main [CI #277](https://github.com/mkusaka/renovo/actions/runs/53023420415)
actually completed both test and SCM-observation; test1793 Rust+34
skips and881 Python, same exact candidate #275 package identities,
actual recovery. Actual long Reference #107 was still active at
the subsequent urgent main update; no terminal claim yet.

Urgent known Node lock-owner stage/recovery exact
`9b41a4166c31ca91b1662f06dc6a6a44f530936490a5e110858325ce5a8cab16`
[CI #278](https://github.com/mkusaka/renovo/actions/runs/53024473208)
terminal test success, expected SCM branch skip. Actual official
1798 Rust +34 skips, Python881, packaged x64 archive
`4c76e3cda9f77dacffdbc3aacf51c5ccc0f55c5a92ff4971fff9f14653277ca6`
and binary
`6104ad5157120b334926285d78482b69531343380a4bf768963b0df1950d397a`,
actual crash interruption exit72, wrong digest refused, restored
prior, unchanged source and no retry rename. Exact normal main FF
readback19:33:31.451 UTC after candidate CI. The new main's own
fast/native/Reference checks are independent; no protected signed
or deployed output is inferred.

[Exact selected terminal rows](recovery-evidence/repaired-chain-hosted-gates.json).

The older exact grouped
`436ac9431b0f496c95b6099743e28a289240b49c45f0e2cb96cbe85758b30c35`
[Reference #107](https://github.com/mkusaka/renovo/actions/runs/53023420363)
now also **actually completed all compare/verify/fuzz/coverage**
successfully through the urgent main update. Actual public result
19:33:58.649 UTC,27/27 stages, failures={}, native binary
`78f00a5f0baee6c528578c664560aa1761d1a9d10169ed98b5facc1b21cb2f3c`
and helper
`460f29869c930dbfca5f14572a0a5a8130f0161a3b5005421a2c6e48a4382519`.
Verify actual26 models360 proof obligations/200 controls,
36 successful Kani harnesses, Verus14/0, Miri3x3.
Coverage lines58636/66973 (87.55%), functions5497/6176
(89.01%), regions73115/85425 (85.59%), above all required minima.
Bounded fuzz290280/962552/347811, each91s. No newer proof
registration or latest urgent long gate inferred from this old
exact result. [Actual terminal selected rows](recovery-evidence/repaired-chain-hosted-gates.json).


### Exact repaired Reference main confirmation

Exact f1915417 main Reference111 reached actual green on all four required
jobs. The final public replay reported 27/27, failures {}, both branches_sha1
and branches_sha256 passed (the original actual Ref108 and Ref110 failures
now resolved on this exact repaired source); binary SHA256
6de405b82850c027f9fbf6363a630c76f01de4b3938252e0c5c4eb08e9cbf44f, helper
e859683db0d7b2a55109db8560b3b657b51fb49ea26cd3344729b6a3144ee069. Actual
verification 36 Kani harnesses successfully verified, Verus14/0,
three Miri runs 3/3 each. Coverage lines86.70%, functions88.26%, regions84.83%
above 85/85/80 floors. Actual bounded fuzz counts 294368, 867442 and 343832,
91s per manifest/registry/lock target. Earlier independent expanded proofs
and targeted cases are not automatically part of this exact hosted scope.
Native103 both architecture jobs actual success (1815/1815+34, 888 Python,
same exact recovery conditions); main fast287 actual plus SCM success.
Candidate288 and 289 separately actual green. No manual dispatch,
review/signing/attestation or promotion; artifact upload on workflow_dispatch
only, push-main native execution has empty retained ZIP inventory.
