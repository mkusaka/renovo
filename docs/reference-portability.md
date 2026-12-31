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
