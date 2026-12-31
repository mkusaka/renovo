# Offline recovery checks

Run the [release client test](../scripts/test_release_cli.py) from the
repository root on Linux x86-64 or AArch64 with Python 3.11 or newer and
Git with SHA-256 object support.

```sh
PYTHONPATH=scripts python3 -B -m unittest -v \
  test_release_cli.ReleaseClients.test_signed_pair_recovery_across_two_reviewed_revisions
```

A passing run reports one successful test. A skip on another platform
provides no recovery evidence. No Cargo build, network access, GitHub
credentials, existing deployment directory or signed release is needed.

## What the test exercises

The fixture creates two commits in a temporary SHA-256 Git repository.
Each has a different README and a separate pair of deterministic archives
containing inert ELF headers for x86-64 and AArch64. The archive payloads
never execute. The deployment directory is private and temporary.

Each invocation starts the actual [activation CLI](../scripts/activate.py)
with a private home and a search path containing Python, Git and a local
GitHub CLI substitute. It checks the two private archive digests and exact
verification arguments, reads synthetic certificate claims through the
[production parser](../scripts/verify_candidates.py) and checks that the
private archive copies are removed on both success and failure. The
selected executable digest is checked independently of the link text.
The initial installation exercises the existing unpinned rollback mode.
Every subsequent activation also supplies an independent pair digest
constructed from the synthetic fixture's archive hashes and expected
signing identity before invocation. A real promotion requires an
[operator-reviewed summary](release.md#pin-the-reviewed-pair-before-promotion).

| Step | Observed result required |
| --- | --- |
| Install the first revision from an empty directory | Select the first binary |
| Install the second revision with the first digest as the expected selection | Select the second binary |
| Return to the first checkout with inconsistent signing attempts | Reject and retain the second binary |
| Repeat with a mismatched signing workflow digest on one archive | Reject and retain the second binary |
| Restore matching claims for the original pair | Roll back to the first binary |
| Repeat the rollback using the stale expected second digest | Reject and retain the first binary |
| Retry after observing the actual first digest | Confirm the current selection without changing its digest |

The Linux x86-64 run exercised all seven invocations and fourteen
simulated attestation commands. Each rejected command must emit only the
generic diagnostic on stderr and no success receipt. Every step checks
for leftover pending links. The stale retry models a lost acknowledgement.
It does not interrupt a live service.

## Related evidence

```sh
PYTHONPATH=scripts python3 -B -m unittest \
  test_release_cli test_verify_candidates test_rehearse_activation test_activate
```

The [switch tests](../scripts/test_activate.py) independently inject
process exits around link and rename operations, directory sync failures
and invalid executable replacements during sync. The
[namespace rehearsal](../scripts/rehearse_activation.py) simulates
already verified signing identities and exercises the runtime probes on
separately supplied builds. Its mock returns the same run and attempt
for both archives. The release client test covers the earlier certificate
parsing and pair matching step.

No test here authenticates a real signature, proves a target filesystem
survives power loss or authorizes promotion. Follow the
[release procedure](release.md) for the independent source, signature,
deployment and shadow checks before any real switch.

## Selector interruption and dispatch review

To exercise the process boundary and the composed review on Linux, run

```sh
PYTHONPATH=scripts python3 -B -m unittest -v \
  test_rehearse_activation.ReleaseRecovery.test_receipt_loss_boundaries_require_fresh_expected_selection_and_review \
  test_release_cli.ReleaseClients.test_dispatch_cli_rechecks_both_native_receipts_and_hosted_attempt
```

The first test interrupts real temporary pointer changes before replacement,
after replacement and after directory sync. A fourth invocation returns
normally. It checks stale retries, a competing third selection and a
freshly reviewed retry. The pending pointer left before replacement can
be reused only after validating the target and repeating the required
reviews. The [selector model](../verification/activation_retry.smt2)
also considers a restart that loses an unsynced pointer change.

The second test joins two inert archives, native receipts, a real clean
SHA-256 checkout and simulated GitHub CLI replies in one subprocess.
It accepts a later verification attempt for a complete signing pair,
rejects a run that changes during review and rejects an inconsistent
inventory before the first remote query. It makes no network requests
and creates no real signatures.

## Fresh planner processes across local rollback

Use the approved 16-pair public npm corpus and two distinct trusted local
Linux builds. Run as an unprivileged user with a private scratch parent.

```sh
python3 -B scripts/rehearse_public_restart.py "$PREVIOUS" "$CANDIDATE" "$PUBLIC_SHADOW" \
  --scratch "$SCRATCH"
```

The rehearsal activates the previous build in a temporary directory,
switches to the candidate and rolls back. Each selection first passes the
approved public shadow audit. The driver then starts a fresh process
through `current` for each pair, checks its executable inode through
`/proc` before sending input, and verifies its report and the selected
digest again. The rollback's report digests must match the original
selection. The output counts processes and exact matches. On a local
run all 48 processes succeeded, with 16 exact matches after upgrading
and 16 after rolling back.

Each fresh process has a 15-second deadline and a 16 MiB stdout
limit. Any stderr output fails the check. The driver enforces the
limit while reading, kills the process group on failure and reaps the
child. The focused tests use native processes that leave stdin unread
or continuously write stdout. Both checks verify closed pipes, reaping
and the unchanged selected digest.

```sh
PYTHONPATH=scripts python3 -B -m unittest -v test_rehearse_public_restart
```

This restarts individual planner processes in disposable storage. It
does not restart a service supervisor, replay production traffic, sign
an archive or authorize deployment.

For two separately reviewed source revisions, use the original verified
local preview directories and distinct full Git object IDs. Each archive
digest must also be independently established. No archive needs to be
repacked to match the other revision's README or dependency inventory.

```sh
python3 -B scripts/rehearse_public_restart.py "$PREVIOUS" "$CANDIDATE" "$PUBLIC_SHADOW" \
  --scratch "$SCRATCH" --overlap --cycles 20 \
  --packages "$OLD_DIST" "$NEW_DIST" --package-sources "$OLD_ROOT" "$NEW_ROOT" \
  --package-revisions "$OLD_REV" "$NEW_REV" --package-digests "$OLD_SHA256" "$NEW_SHA256"
```

Each receipt checks the archive digest, manifest, executable identity,
architecture, and the exact LICENSE, README and Cargo.lock-derived
SBOM for that revision, using bounded blobs from the pinned local Git
commit. The original source metadata is not overwritten, amended or
taken from mutable worktree documents. The repositories must already be
at the specified revisions, and lazy fetch and network protocols are
disabled. The ELF inspection also records GLIBC symbol and DT_RELR
requirements. Both archive receipts must be identical before and after
rollback and across all complete cycles. Local builds still need their
own independently established source/build provenance; the package
receipt is not a signature or authorization to publish.

## Disk write failures

The Linux tests set `RLIMIT_FSIZE` in a child process to trigger a real
`EFBIG` during activation staging and archive creation. Activation keeps
the previous selection and cleans its staging files in both unnamed and
named staging modes. A retry without the limit installs the candidate,
and a rollback restores the previous selection. Packaging preserves the
prior `renovo.tar.gz` and `SHA256SUMS` byte for byte and removes its
temporary directory when archive creation fails.

A separate fault-injection test returns `ENOSPC` from activation's unnamed
staging open. The error propagates without falling back to named staging.
This test simulates the error without filling a filesystem.

Run both suites from the repository root.

```sh
PYTHONPATH=scripts python3 -B -m unittest test_activation_interruption test_package
```

## Recover a package pair after replacement fails

Run the packager with one writer in a private output directory. It accepts
either two absent output files or a regular archive and matching manifest.
It retains a hard link to the previous archive until both replacements
succeed. A failed manifest replacement restores the previous archive. On
a first build it removes the newly placed archive instead.

If rollback also fails or the process exits after replacing the archive
but before replacing the manifest, staging may remain in a private
directory beneath the output directory. When replacing an existing pair,
that directory holds `previous.tar.gz`. Stop all readers and writers.
Supply the exact staging directory name (not a path) and the independently
established digest of the original archive:

```sh
python3 -B scripts/package.py --out "$DIST" \
  --recover-previous "$STAGING_NAME" --approved-previous "$PREVIOUS_SHA256"
(cd "$DIST" && sha256sum -c SHA256SUMS)
```

The Linux command checks the existing canonical manifest, the archive
and the explicitly named staging directory without following their
symbolic links. The digest must match the manifest and the saved archive
before replacement; it never searches for or guesses a previous package.
It syncs the saved bytes and the relevant directories and then rechecks
the recovered pair. A successful result reports the digest and whether it
actually restored the archive. If a previous recovery already installed
the approved bytes, a retry confirms the same pair without another rename.
The command does not delete unrelated staging files.

For an ambiguous first build or a missing trusted prior archive, set
`--out` to a fresh directory and verify the regenerated pair. If the
preview was signed, establish the original digest from authenticated
evidence; a local checksum and this recovery receipt do not authenticate
a signature. A regenerated pair needs independent verification.

A local test interrupts a separate packager process just after the first
replacement, rejects a wrong digest, restores the old archive byte for
byte through the CLI and confirms a retry. Additional cases reject
ambiguous file types and simulate a lost directory-sync acknowledgement.
The [abstract recovery model](../verification/preview_recovery.smt2)
checks the corresponding serialized state transitions separately; it
does not establish filesystem crash durability.

This is exception recovery. The archive and manifest require separate
renames, so a concurrent reader or unexpected process loss can still
leave a mismatched pair. Check both files before using them.

```sh
PYTHONPATH=scripts python3 -B -m unittest test_package
```

### Rehearse recovery of a real local preview

With an already reviewed local binary and its unsigned preview package,
the [preview recovery driver](../scripts/rehearse_preview_recovery.py)
runs a disposable interruption/recovery exercise. Supply the independently
checked archive digest and a trusted scratch parent. Run from the
checkout with the same README, license, Cargo.lock and fixture inputs
used for that package:

```sh
python3 -B scripts/rehearse_preview_recovery.py \
  --binary "$RENOVO" --dist "$DIST" --approved-archive "$ARCHIVE_SHA256" \
  --scratch "$SCRATCH"
```

The driver verifies the package against the binary, makes a bounded
private copy, interrupts a separate packager process just after the
first archive replacement, rejects a mismatching prior digest, restores
the original archive and confirms a retry without another rename. It
rechecks the archive/manifest/inventory and extracts only the previously
verified executable to compare a local mixed plan byte for byte. The
source binary and package remain unchanged. The replacement input is
inert and is never executed. No release or signing approval is granted.

A real local rehearsal on path-remapped stable-Rust revision
`b5a8606639f71fc2a9128f0027e60c13f8df3eb93e3d8fd7571db0b1c3d90fd4`
verified archive
`e110a19a6d89e7a056830267b3bf483f392cfaea9af74edb71b26cc385e6dd18`,
binary
`ea0fd17cb5b71465dfcf6720718034375909803e9d8f7c128293d414f2d4aeca`
and lockfile inventory
`1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`.
The packager exited at the injected boundary with status 72; wrong-pin
rejection, restoration, idempotent retry and original source checks
all succeeded. The restored executable's mixed plan matched the
original bytes (SHA-256
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`).
All 20 focused package and rehearsal tests also passed. This establishes
local package recovery for this build, not deployed-system recovery or
signed provenance. Both native preview builds and the main CI test job
now require the disposable recovery rehearsal as a separate step.
The step compares the actual native package and returns only the
aggregate receipt; no release artifact is changed or signed.

The later [hosted CI run 212](https://github.com/mkusaka/renovo/actions/runs/52972658110/job/164012174004)
at source
`177805206f4c9b088996e841ef131ea7fb9c8d9ab115a99d8ab120df5fde4cac`
completed the new named recovery step on its actual path-remapped native
x86-64 archive. The recorded archive SHA-256 was
`836b6ac5cd4fdc3895700562bc20550e00ab972ee5951a22e999d8f18dda4b89`,
binary SHA-256
`a3f15d55dfc01c35e6882fe7b39bc7867b6c4b7e3d933cd93719c1c6e162de57`
and SBOM SHA-256
`1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`.
The real interrupt exit was 72, the wrong pin was refused, restoration
was true, the retry performed no rename, the source archive remained
unchanged, and the mixed report SHA-256 again matched
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`.
The test job also completed 1,580 of 1,580 Nextest cases (34 skipped),
795 Python tests and its later mutation, scale, paired, rootless OCI,
networkless and native-lockfile worker steps successfully. The branch
run did not exercise the main-only SCM job, the separate Reference
workflow, either target's signed provenance or the main-push AArch64
recovery gate.

The later corrected main's [native candidate run 74](distribution.md#native-recovery-on-corrected-main)
completed the actual recovery step on both x86-64 and AArch64, with
per-target independent archive/executable receipts, the same approved
SBOM and exact restored mixed-report digest. Neither native job
authenticated signatures or performed a deployment.

### Shadow storage diagnostics

The standalone shadow command returns exit code 2 for incomplete
evidence. A storage failure can occur while copying an input, flushing
a temporary file or collecting a bounded output. Standard error
distinguishes exhausted storage, exceeded quota and the file size limit
when the operating system supplies the corresponding error number.
It omits the input name, private path and underlying exception text.

Check available space, inode counts, account quota and file size limits
on the actual temporary filesystem. Set `TMPDIR` **before** starting
the command to a private, writable directory with sufficient headroom.
Keep the same approved input pairs, binary and budgets. Rerun the whole
corpus. Discard partial results from the failed attempt. Never remove
unrelated files to make room. A different temporary filesystem can
affect timings, so record that change with the measurements.

### Keep a planner open across the switch

Add `--overlap` to the public restart command above. The driver starts a
planner through the current selector and checks its executable inode
before changing the selection. While the planner waits on standard input,
the driver completes the next shadow audit and switch. It verifies that
the selector changed and the waiting process still uses its original
image. Only then does it send the first reviewed snapshot. The report
must exactly match the one from that image before the switch.

An additional interruption test uses a real disposable selection switch
and native waiting process, with a controlled clock reaching the deadline
just after the switch. The old child must be killed and reaped, but the
completed selection change is retained. Retrying with the old expected
digest fails before spawning another child. Only an explicit rollback
using the observed successor restores the previous selection. The test
does not pretend the failed planner acknowledgement also rolled back a
completed switch.

This check runs once on upgrade and once on rollback. A successful report
adds `overlap_exact_reports` with value 2 alongside the 48 fresh launches.
The 15-second probe deadline includes the time spent switching. A blocked
switch can delay timeout handling until the callback returns. The test
uses a disposable selector and never restarts a live service.

For repeated measurements on a single executable see the
[public shadow soak](soak.md).

### Check the local packages for both selections

For two trusted local builds on the same Linux architecture, append
`--packages "$PREVIOUS_DIST" "$CANDIDATE_DIST"` to the restart command.
It can be combined with `--overlap`. Without separately pinned source
arguments, both packages must match the current checkout's README,
license and lock inventory. For distinct reviewed source revisions use
the independent package sources, revisions and archive digests as
described in the public restart command above. Keep the original compiler
on PATH for the build path check. The driver streams each archive,
checks its manifest and compares the executable with the actual switch
input before activation and again after rollback. Success includes
`local_previews.previous` and `local_previews.candidate` with the checked
archive, executable and SBOM digests. The rehearsal never launches a
file extracted from an untrusted archive. Use the separate
[signed dispatch review](distribution.md) to authenticate provenance.

### Repeat the package and process checks

Combine `--cycles 20` with `--overlap` and `--packages` to repeat the
rehearsal in one Linux driver process. Each cycle creates a new private
installation. It checks both package receipts again, compares the
rehearsal report with the first cycle, and requires the descriptor count
to return to the original count. A nonblocking `waitid` check requires
that the driver have no remaining direct children. This check does not
measure system-wide descendants or a production supervisor.

The supported count is 1 through 20. One cycle retains the original
output format. Repeated runs return a single `per_cycle` report, cycle
count, descriptor count and median and maximum cycle durations in
milliseconds. Any failure suppresses the aggregate report.

### Exercise native restart probe fixtures

Run the Linux restart tests independently before the full CI sequence:

```sh
python3 -B -m unittest discover -s scripts -p test_rehearse_public_restart.py -v
```

The timeout and output-bound cases compile native test executables with
`cc` and install those exact bytes as the disposable selector's image.
One process waits without reading stdin; the other continuously writes
stdout. Unlike platform applets, neither depends on its invocation
name or distribution packaging. The driver launches them through the
unaltered `current plan` arguments. The production process, executable
identity check, timeout, output bound, stderr rejection and child-reaping
assertions are unchanged. The Linux focused tests require the native
compiler rather than skipping these cases when a utility is unavailable.

Local Debian 13 x86-64, Python 3.12.16: all 14 restart tests passed with
the native standalone commands. A separate synthetic multicall executable
dispatching only on its applet name reproduced two failures before this
adjustment (premature pipe failure or stderr, and a missing 4,097-byte
output-limit read). The adjusted suite passed all 14 cases with the
synthetic multicall commands too. This establishes the fixture's behavior,
not verification on the Ubuntu 26.04 hosted runner or a live service.
The full suite and deployment checks remain separate acceptance gates.

A second comparison used the actual
[uutils coreutils 0.10.0 upstream multicall release](https://github.com/uutils/coreutils/releases/tag/0.10.0)
for Linux x86-64 musl, with the published archive SHA-256
`adc1f8b15b58ee12ca9ac9db032637dc49964551663e5d5f233db72810556cb3`.
Only the disposable test PATH contained its `sleep` and `yes` applets.
Invoking the copied executable as `current` directly returned exit 1
and the diagnostic `coreutils: unknown program 'current'`. The original
two targeted restart cases failed on those real multicall bytes. The
earlier applet-name adjustment, including the additional expired-overlap
case, passed all 15 tests on that upstream archive. However, the
[hosted retry](https://github.com/mkusaka/renovo/actions/runs/52963072453/job/163980427407)
on Ubuntu 26.04 still failed the same two cases despite preserving the
applet names. The tests now use independent native probe fixtures
instead of relying on the distribution's applet bytes. The upstream
archive experiment alone did not establish the exact hosted cause
or successful hosted verification.

The native-fixture suite passed all 15 cases locally with the ordinary
GNU utilities on PATH and again with the verified upstream uutils
multicall applets. These tests verify the fixture-independent probe
behavior. A new hosted run is still required to establish successful
verification on that runner. The subsequent local Python discovery run,
with the upstream multicall utilities still on PATH and the recovery,
soak and Git-tool selection changes included, passed all 749 tests
with no skips (119.581 seconds).

The follow-up [hosted CI run](https://github.com/mkusaka/renovo/actions/runs/52966971514/job/163993360972)
on `c691bf9` then passed in the Ubuntu 26.04 environment: the Python
suite completed 737 tests in 40.950 seconds, and the full test job
succeeded. Nextest reported 1,526 passed and 34 skipped; the workflow's
subsequent mutation, scale, paired, OCI and pinned npm/Cargo/Bundler
worker checks all completed successfully. This closes the reported
restart-fixture failure for that revision. The branch run did not
exercise the main-only SCM observation and is not evidence for any
later integrated tree.

### Local recovery using distinct build profiles

A Debian 13 x86-64 rehearsal used the stable-Rust release and debug
executables of the same candidate source revision. Their SHA-256 digests
were `3aee7324755dc0650eb8104d73a93108ce7f4f68dff76327e2974366f6f8e226`
and `cf50a615f14e1c1af1d55407f9acf833894b509a03ad8c127ffdd3b843b28e3b`.
The independently exported 16 public npm pairs matched commitment
`1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be`.

The public switch driver completed three switches, one idempotent
replay and two rejected attempts; the observed rollback took 832.915 ms.
The restart driver completed 48 fresh planners, two planners overlapping
switches, and all 16 exact report comparisons on both upgrade and
rollback. These distinct build profiles exercise local executable
selection and report stability, not an upgrade between distinct source
revisions. No package, signing, isolated worker or live service claim
is established by these measurements.

### Twenty complete cycles across distinct reviewed native previews

The Debian 13 x86-64 rehearsal used independently identified,
path-remapped official-stable Rust builds from distinct source revisions,
rather than two build profiles of one revision:

| Input | Previous preview | Candidate preview |
| --- | --- | --- |
| Source Git object ID | `b5a8606639f71fc2a9128f0027e60c13f8df3eb93e3d8fd7571db0b1c3d90fd4` | `177805206f4c9b088996e841ef131ea7fb9c8d9ab115a99d8ab120df5fde4cac` |
| Local archive SHA-256 | `e110a19a6d89e7a056830267b3bf483f392cfaea9af74edb71b26cc385e6dd18` | `deea6fb0b7360c9e4530d1741d52b21ddb334b3c3cf4c1047454e31c53c3d5ce` |
| Local executable SHA-256 | `ea0fd17cb5b71465dfcf6720718034375909803e9d8f7c128293d414f2d4aeca` | `ab12d8336c02486d3b7168bc71f252793e46b296c0a4442836e9022d1e8e767e` |

Both native receipts reported the independently verified common SBOM
SHA-256
`1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`,
architecture x86-64, maximum required GLIBC symbol version 2.39 and
no required DT_RELR marker. The source READMEs differ; each package was
verified against its own pinned Git objects, not modified documents or a
regenerated archive. The public corpus commitment was
`1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be`.

The actual restart command used separate package/source/revision/digest
arguments, `--overlap` and `--cycles 20`, and exited zero. Every private
installation selected previous, candidate and previous in order.
All results and both package receipts agreed across twenty cycles.

| Observed operation | Complete result |
| --- | ---: |
| Verified selections | 60 |
| Fresh planner processes | 960 |
| Old planner processes overlapping each switch | 40 |
| Exact upgrade report comparisons | 320 / 320 |
| Exact rollback report comparisons | 320 / 320 |
| Exact overlap report comparisons | 40 / 40 |
| Descriptor count, unchanged | 4 |
| Remaining direct children at cycle boundaries | 0 |
| Median / maximum full cycle | 5,940.384 / 8,310.494 ms |

A separate recheck after the twentieth cycle confirmed both original
Git HEADs, archive digests, executable digests and an empty private
scratch parent. The candidate package also passed an independent real
packager-interruption rehearsal: exit 72 at the injected boundary,
wrong digest refused, original package restored, idempotent retry with
no further rename, source unchanged and exact mixed plan SHA-256
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`.
These independently built local archives are distinct from the hosted
runner archives at the same source commits.

The observations establish repeated disposable upgrade/rollback and
interrupted package recovery for these reviewed unsigned local previews
on this shared host. They do not establish signing, a production service
restart, real deployment filesystem power-loss durability, other
architectures or correctness of a later source revision.

### Third-continuation hosted native recovery at exact main

At `e655d34ea7800e1e4cbc9ab065bb2478751e18311cffd92222aaf9b5f588e1d1`,
[CI #216](https://github.com/mkusaka/renovo/actions/runs/52980575307)
completed both the
[Ubuntu test job](https://github.com/mkusaka/renovo/actions/runs/52980575307/job/164038474754)
and
[SCM observation job](https://github.com/mkusaka/renovo/actions/runs/52980575307/job/164038475299)
successfully: 1,617 Nextest tests passed, 34 skipped, 809 Python tests
passed, package recovery, rootless/networkless/paired and independent
offline package workers passed. The test job's separate archive and
executable SHA-256 were
`656d9fd32b8ee83dbf136c4e2fa32824960e9550e3ddd9948f2e8a60ca045058`
and `fd36be2bcd150dc0950b066d19cb1766fdcc331b1ca4a62fee98d8e4b6e7974a`.
Its actual interruption exit 72, wrong-pin refusal, restore, no
second rename and unchanged source were observed in the runner output.

[Native preview #75](https://github.com/mkusaka/renovo/actions/runs/52980575199)
at the exact same revision completed both Ubuntu 24.04 architecture
jobs, including the real interrupted native package replacement step:

| Input | [x86-64](https://github.com/mkusaka/renovo/actions/runs/52980575199/job/164038474347) | [AArch64](https://github.com/mkusaka/renovo/actions/runs/52980575199/job/164038474999) |
| --- | --- | --- |
| Archive SHA-256 | `c4e74db899741adc60089c364a5fa123d2ab3133f739c625601007f085fb2537` | `de2d40fe527f58adcf1f100b9704a67bf30f52535ab9e81405cf4d3e861a2265` |
| Executable SHA-256 | `fefb28b9635eccadc59d150699642c15f0b03d8e71a070dff4890548bd4e74a4` | `2d10284349b2685e627779b125a967d1dd1c9913eb460b6dab698e599da3d21b` |
| Nextest pass/skip | 1,617 / 34 | 1,617 / 34 |
| Python tests passed | 809 | 809 |
| GLIBC maximum / DT_RELR required | 2.39 / false | 2.39 / false |
| Interrupted exit / rejected wrong pin / restored | 72 / true / true | 72 / true / true |
| Retried rename / source unchanged | false / true | false / true |

Both native receipts shared SBOM SHA-256
`1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`
and the recovered mixed plan SHA-256
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`.
Artifact upload, manual review, external signing and promotion jobs
were skipped on that push; success here is actual unsigned native
recovery evidence, not release authorization, a new live deployment
or a general proof of power-loss durability.

#### Fourth-continuation branch verification

The [CI #217](https://github.com/mkusaka/renovo/actions/runs/52981016227)
at `3da816c0241d171aa2363a84689b41e66c67c53b02dadd2b0774f81a85ea9986`
completed its [test job](https://github.com/mkusaka/renovo/actions/runs/52981016227/job/164039915896)
successfully: Nextest 1,641 passed/34 skipped, all 823 Python tests,
mutation, shadow, scale, fuzz check, loopback TLS, paired process,
rootless OCI/networkless isolation and offline npm/Cargo/Bundler workers
passed. The actual packager-interruption result in that job was exit 72,
wrong pin refused, original restored, idempotent retry with no rename,
source unchanged. Its archive SHA-256 was
`bfe4bd43b408376d5e4d827f0dd38203f1720e8e2c422247ade0e51d52521ab7`
and its binary SHA-256 was
`2e3bad4ba69f2ea8ca744b08164bd0d51636dacd1f17a24dac2791d691620365`.
The shared SBOM and exact mixed-report hashes matched the prior
revision's native recovery above. Branch-only SCM observation was
skipped; it is not a main SCM observation result. Main fast-forwarded
to the exact candidate, and the newly scheduled main
[CI #218](https://github.com/mkusaka/renovo/actions/runs/52982444425),
[Reference #80](https://github.com/mkusaka/renovo/actions/runs/52982444386)
and [native preview #76](https://github.com/mkusaka/renovo/actions/runs/52982444426)
were still running at the 14:33 UTC observation.

### Fourth-continuation hosted native recovery and remaining comparison failures

At main `3da816c0241d171aa2363a84689b41e66c67c53b02dadd2b0774f81a85ea9986`,
[CI #218](https://github.com/mkusaka/renovo/actions/runs/52982444425)
and [native preview #76](https://github.com/mkusaka/renovo/actions/runs/52982444426)
succeeded. Both separate Ubuntu 24.04 native jobs completed 1,641
Nextest tests (34 skipped), 823 Python tests, actual native package
verification and the interrupted replacement rehearsal.

| Input | [x86-64](https://github.com/mkusaka/renovo/actions/runs/52982444426/job/164044657431) | [AArch64](https://github.com/mkusaka/renovo/actions/runs/52982444426/job/164044658143) |
| --- | --- | --- |
| Archive SHA-256 | `5996ba8e3653299eaaad1c23ce20e8ea77b5516b367586d8e140d952d89f536a` | `c15855e3dff94c0fc9adcbdfe15670f9a1277d55daa1e9d72f534fe33f77be6e` |
| Executable SHA-256 | `2c69855ab43125c69e6f09a4d79226ede09619ce6b7b9f26d93f64fdabec0475` | `df49288b41bfe50d20e034a81ee57ca33c4c25896cfd1943633a504f62109bfd` |
| GLIBC maximum / DT_RELR required | 2.39 / false | 2.39 / false |
| Interrupted exit / wrong pin refused / restored | 72 / true / true | 72 / true / true |
| Retried rename / source unchanged | false / true | false / true |

Both native jobs reported the common exact SBOM
`1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`
and recovered exact mixed report
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`.
Signing/review/attestation jobs were skipped; these are unsigned
native recovery observations, not successful signature or external
deployment.

The same commit's
[Reference #80 compare](https://github.com/mkusaka/renovo/actions/runs/52982444386/job/164044657165)
actually failed two independent stages:
`ecosystem_literal_more_oracle.py` and `public_replay.py`.
The local fixed-reference comparison of the first stage reproduced
54 upstream and 104 native successful observations, but its hosted
failure remains distinct and must be diagnosed, not relabeled as
queued or passed. The runner used Node 24.22.3 and pnpm 11.29.1,
different from the local Node 24.24.0. The earlier exact main
`e655d34…` [Reference #79 compare](https://github.com/mkusaka/renovo/actions/runs/52980575192/job/164038474630)
likewise actually failed `public_replay.py`. The other reference
jobs were green, not the whole workflow.

### Preserve reviewed Go/Cargo/Bundler companion holds in the public replay

The previously frozen public corpus expected ordinary manifest-only
edits even for projects with a real tracked companion lock. Once the
production Go guard was strengthened, a reproduced local e655 replay
passed 24 out of 27 stages: `public_corpus` and both Git SHA-1/SHA-256
`public_branches` stages failed. The independent exact archived
e655 scripts, Rust-equivalent wave3 executable
`0a11d7d8ee5b276ce21172dcc8c2ca9c80f56c04cc788c63ce661b803e668b88`,
pinned public corpus and prior independently identified Actions helper
`b50c109ca580c53ce29d4b95c718e5c0758e06972ec9a66fad80cb726f7ad5ba`
produced the [redacted local stage outcome](recovery-evidence/e655d34-public-replay-failed.json).
This was a local reproduction, not reconstruction of the hosted
failure's suppressed details. All other 24 stages succeeded there.

The correction retains **exact** old plans and the strengthened
production guard; no Rust production code is changed by this repair.
Three Go fixtures retain their previous native plan bytes across the
independently pinned pre-guard reference executable and both wave3/4
native builds:

| Fixed public project | Dependencies / groups | Exact original plan SHA-256 | Now-held / allowed ordinary patch |
| --- | --- | --- | --- |
| gtok | 6 / 6 | `054ee840b763c52341487024042d4fc6a7d3bf7600554a701ea2f072a662b2b4` | 5 / 1 |
| modi | 23 / 19 | `baabc844c38f1e5a9928451f715417ae3435f7bcc8a5575f3bdaecafc3affb60` | 18 / 1 |
| trending | 16 / 13 | `0392002bcf807933ecc144aae7329a82aca749c6bddb61901fe497f42cfdc504` | 12 / 1 |

Every held group must return the exact artifact verification diagnostic,
exit 1 and zero stdout for both native patch and branch. The corrected
branch script observes refs, HEAD, physical index, worktree bytes and
absence of added files after each refusal, not merely refusal status.
Each positive toolchain patch must change precisely the single reviewed
`go` or `toolchain go` version literal and no companion bytes.
Full unfiltered provider comparison remains refused in the held Go
scope, while the separately restricted, same complete manifest and
sum inventory (non-toolchain releases set to their exact current
values) independently compares all original extraction and exactly
one permitted peer toolchain edit in each project. Recovery, stale
retry, stage check, contested withdraw/restore and symbolic-ref cases
are still exercised on the first actually applicable branch.

Source repair
`7aee93f843988f08af186ef7202a67ab19db629fc46bab31c9cc9fc559ced896`
passed all nine corpus projects and both nine-project SHA-1/SHA-256
branch runs on **each** fixed wave3 and wave4 executable (six actual
commands, all exit 0, trusted Git 2.56.1 for the four branch commands).
Each wave3/4 corpus preserved its 81 groups, with 35 deliberate Go
module holds and 46 real allowed groups including three toolchain
positives. The old permissive baseline executable was deliberately
rejected on all three Go fixtures. The corrected public corpus/branch
Python suites passed five and eleven tests, respectively, including
negative controls for unexpected plan digest, generic provider failure,
nonempty/wrong held output, ref/index/file mutation and modified
toolchain bytes. The same exact archived repair and fixed wave4 debug
binary SHA-256
`07d9ecfccb9c5cbf0a8bce2479f3c010d37e5250dde7865e0725e2172ad5f67d`
with the preserved older Actions helper completed **all 27 public
replay stages** successfully (the
[redacted run result](recovery-evidence/3da816c-public-replay-fixed.json)).
This is local fixed-input evidence; the helper's later exact production
build and the hosted workflows remain distinct.

The subsequent production Cargo/Bundler counterpart guard requires a
separate expectation update only on a revision where that guard
exists. Independently pinned native wave4 and wave5 plans were again
byte-identical for both reviewed fixtures:

| Fixed project | Dependencies / groups | Unchanged plan SHA-256 | Wave5 ordinary hold / allowed |
| --- | --- | --- | --- |
| lunox | 2 / 2 | `e92373f40d36c3c654530c4340b79aa1b4d60f62e11d11010e06d06a617d1258` | 2 / 0 |
| sentry-ruby-issue-repro | 9 / 5 | `7051461894bd194e1e49337862c7c1e961d0b1e8be08a921992cedcf4cdc36e3` | 5 / 0 |

The positive independent read-only provider audit for these two
projects still compares every original dependency, two/five groups
and two/five intermediate manifest edits; this is not permission to
publish a stale lock. All seven ordinary patch and branch calls must
instead return the exact paired verification hold and leave the
complete local state unchanged. The five-file follow-up
`cbd026dcc926c5a8fa87e7643133755cb0fd7ebb7d94db8499255b57a3e558b4`
passed all nine public corpus projects and both nine-project branch
replays (SHA-1/SHA-256, Git 2.56.1) on the exact retained
wave5 production binary
`7572c6b9d17152e7b2305d8cb36bc401dfe96026061c069d4d0f3e2e2db6013d`.
The same 81 groups now contain 42 reviewed artifact holds and 39
ordinary allowed groups; independent paired artifact routes retain
their separate positive tests. All six and twelve targeted Python
corpus/branch tests passed, including guards against inaccurate
read-only peer counts or a branch attempt changing protected state.

The same retained wave5 production executable with the corrected
corpus/branch driver overlays initially completed
[26 of 27 replay stages](recovery-evidence/83b578e-public-replay-before-ruby-fix.json).
The single additional failure, `public_ruby_lock`, also expected a
manifest-only controlled patch while the tracked Gemfile.lock existed.
Its independent historical graph and mutation checks must not be
weakened.

The follow-up
`fcc52c48fe0cc9ee3b1c3b6d4ad4af4aa7e90422b204e784b1b60c878ec9da01`
preserves the complete historical locked snapshot and every independent
Ruby count. The locked ordinary patch must be denied with the exact
paired verification hold; a **separate in-memory unlocked** manifest
control must produce the same plan and exact independently derived
Gemfile bytes. The original locked envelope is separately rejected as
stale by graph evidence after the synthetic manifest change, and the
follow-up is a read-only replan, not a publication. No paired verified
branch or production guard was weakened. The
[actual direct corrected Ruby result](recovery-evidence/83b578e-public-ruby-lock-fixed.json)
on the same exact wave5 executable and pinned upstream contained:
21 direct dependencies, 89 specs, all 122 stale edges rejected,
nine literals and independently checked manifest edits, initial locked
groups zero, controlled plan/locked hold/unlocked control each one,
follow-up groups zero, and actual reference shadow differences zero,
warnings zero, over-budget false (median 39.314 ms, RSS 23,956 KiB).
All nine Ruby Python regression tests passed with explicit negative
controls for a permissive locked patch or changed unlocked plan/bytes.
The separately required paired reviewed Cargo/Bundler branch routes
retain their own native executable verification.

A reference-wrapper diagnostic correction
`eee9be7eb6b36f0510682ac1cdc4653e0a58602e5b7679ae37cc3af8e0277f74`
reconstructs only the fixed replay's stage ordinal/name and numeric
exit/signal/timeout classification after strictly validating the entire
bounded JSON (unique keys, exact roster, known status and failure
types). It does not emit any failed subprocess output or private
command details. Both Python replay (14 tests) and Reference driver
(8 tests) passed, including malformed/duplicate/unrecognized JSON
and injected extra-output controls. The actual prior e655 redacted
result reconstructs only public_corpus stage 1 exit 1 and branch
stages 25/26 exit 1. Failure still fails the reference gate.

The final corrected wave5 public replay then completed **27 / 27
stages successfully**, empty failure map and exit 0, using exact fixed
production binary `7572c6b9…`, pinned reference/corpus and source
`83b578e3` with the reviewed public fixture/Ruby/diagnostic overlays
`7aee93f8`, `cbd026dc`, `eee9be7e`, `fcc52c48`. All public corpus,
Ruby, Git SHA-1/SHA-256 branch, and performance stages passed in a
single invocation. The older independently identified helper
`b50c109c…` was used unchanged and is explicitly not a newly rebuilt
wave5 Actions helper. The [final local result](recovery-evidence/83b578e-public-replay-final.json)
has SHA-256
`999d00bd370d9ca98e4aafd73df0cc435e4267e6a1d7103759f9c521c689f6d0`.
The exact latest integrated/hosted reference run, independent
same-source helper build and the separate hosted more-ecosystem
comparison failure still require their own evidence.

### Exact optimized wave2-to-wave5 native restart and interruption recheck

A separately pinned pair used the earlier reviewed official release
and the independently built fifth-continuation optimized package.
The candidate package's own exact checkout at
`44435f8eee7ed65c37cb8a923cd89e4f82ae4ab888601b672209d3f6e7926d74`
was read from an independent Git checkout; no newer README, LICENSE,
Cargo.lock or regenerated archive was substituted.

| Input | Previous | Candidate |
| --- | --- | --- |
| Exact source Git object | `177805206f4c9b088996e841ef131ea7fb9c8d9ab115a99d8ab120df5fde4cac` | `44435f8eee7ed65c37cb8a923cd89e4f82ae4ab888601b672209d3f6e7926d74` |
| Release executable SHA-256 | `ab12d8336c02486d3b7168bc71f252793e46b296c0a4442836e9022d1e8e767e` | `9bda08bd7f724722353dd4a6b8f8ae9051863b5a6e45cec7bdfd8ad55597f81f` |
| Verified archive SHA-256 | `deea6fb0b7360c9e4530d1741d52b21ddb334b3c3cf4c1047454e31c53c3d5ce` | `e7be4ae9caddd1fa65ef65d9ab8b1131769c187e25c8ad0ad6060af239c81c84` |

Both actual native archive receipts documented x86-64 GLIBC maximum
2.39/no DT_RELR requirement and unchanged common SBOM SHA-256
`1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`.
The independently pinned public corpus commitment remained
`1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be`.

Five complete fresh installations each exercised previous → candidate
→ previous, with a process overlapping both selector switches.
The [raw paired recovery result](recovery-evidence/wave2-wave5-recovery-5cycles.json)
shows 240 fresh planners, 80 exact upgrade and 80 exact rollback
comparisons, ten exact overlapping reports and 15 verified selections.
Descriptor count remained four; the repeated driver checked no
remaining direct children. The private scratch parent was empty
after the run, both source Git objects and original package hashes
were rechecked unchanged. The median full cycle was 5,643.596 ms,
maximum 6,946.991 ms. This is a repeated functional recovery
measurement on a shared host, not a performance improvement claim.

A separate [actual candidate interruption
rehearsal](recovery-evidence/wave5-interrupted-package.json) injected
exit 72 after the first archive replacement, refused an incorrect
recovery pin, restored the exact original native archive, confirmed
an idempotent retry with no second rename and the unchanged source.
The recovered exact mixed plan SHA-256
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`
matched prior reviewed output. This recheck applies to the exact
unsigned optimized package, not a signature, external deployment or
the durable state of a later revision.

To distinguish earlier local public replay runs using an older
helper, the same-source release executable and freshly built
Actions helper SHA-256
`16ba1b9ffd7f85facd4a63375400831f6cc9c7853404c887bedbc41a2501eb3d`
were also independently used together in
[the exact public Actions history replay](recovery-evidence/wave5-exact-actions-history.txt).
The fixed four public history cases yielded six identical observations,
32 lifecycle and 42 SCM controls, all passed without remote writes.
This is the exact helper-specific stage; the current full fresh
Reference run remains a separate whole-stage gate.

### Fifth continuation hosted preview and worker recovery

The exact branch `verification/continuation-5-20261231` at
`dec3952b87329165a1797f43305807dd8c510a98feb404c8ff00ad348aae3eb3`
(tree `2a7b44e14a1eeea54a65b8d049b44765b34722d41daf1e2e1065099bd23496c5`)
completed [CI #219](https://github.com/mkusaka/renovo/actions/runs/52987203176),
[test job 164060547059](https://github.com/mkusaka/renovo/actions/runs/52987203176/job/164060547059).
The actual hosted job passed all of its steps, including official
Nextest **1,672/1,672**, 34 declared skipped, the deny-warnings Clippy
step, **842/842** Python tests, path-remapped preview packaging and
verification, peer/self-host gates, rootless OCI and actual
worker-generation gates. The SCM-observation job intentionally skipped
on this non-main candidate; this result does not establish a main
observation, arm64 candidate build or signed production promotion.

The actual x86-64 candidate preview and interruption rehearsal emitted:

| Item | SHA-256 |
| --- | --- |
| Hosted unsigned archive | `4802b5c5a3c419530332243b214b5c93b7c8a3fb0f951ef966f9dcfc1deed382` |
| Hosted native binary | `37c9f8bb5700a561afdf5f2865729b2b6fd4e5c498259c4278a7ceadd7bea906` |
| SBOM | `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40` |
| Mixed report | `f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18` |

`interrupted_exit=72`, `wrong_pin_refused=true`, `restored=true`,
`retry_renamed=false`, and `source_unchanged=true`. These hashes are
from the hosted job, not the separately built local wave5 archive.

The same job's actual worker cgroup evidence included the 1,024-direct
update npm lock generation (96,465 lock bytes, 44,965,888 peak bytes
under 268,435,456 maximum bytes), and the three-worker scheduler
fixtures below. The job emitted these measured resident bounds from
its real runtime and all admissions returned their reservations; the
local development host without a delegated cgroup cannot independently
supply this evidence.

| Budget peak reserved MiB | Peak outstanding jobs | Budget stalls | Largest worker peak bytes | Each worker limit bytes | Reserved at exit MiB |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1,024 | 2 | 1 | 36,872,192 | 536,870,912 | 0 |
| 256 | 2 | 1 | 36,941,824 | 134,217,728 | 0 |
| 128 | 1 | 2 | 37,048,320 | 134,217,728 | 0 |

These are hosted platform-specific engineering recovery, not a
substitute for the independent Reference/main checks, the native
arm64 artifact gate or live production private-registry/SCM isolation.

### Fifth continuation exact optimized final public replay

The exact optimized native release and its matching Actions history helper
were built from production source
`44435f8eee7ed65c37cb8a923cd89e4f82ae4ab888601b672209d3f6e7926d74`.
The final corrected driver source is
`f11abd5171eadecec427ae36c10feda6f1263ed2b6585b33f443a55531f854a0`;
there is no difference between these revisions in `src`, `Cargo.lock`,
`README.md` or `LICENSE`. The driver SHA-256 is
`2ef5c48872722e1ceb55124984cb2d156e7f3fbdd8899b67c340c765cc54b218`.

A fresh full Reference run exhausted its local outer 1,740-second limit
before final `public_replay` emitted its report. The completed preceding
stages are independent evidence; the timed-out monolithic invocation is
not a success. The assigned final stage was rerun independently against
that exact release and matching helper, the already prepared verified
Renovate revision `f9ee0f07010bbb1d12c10a3119d24c4d916ff114` (source archive
SHA-256 `bef5ec52209c2b47529063225aa64fb77cc768d61cc178d301be64a952a3556f`)
and the pinned public corpus and npm subset, without repeating the full
setup. The same standalone replay driver's explicit native and helper
SHA-256 approvals were supplied. The isolated driver used Node 24.22.3,
Python 3.13.5, system Git 2.47.3 and its regular sanitized child
environment. The separate fixed Git 2.56.1 evidence above is not being
attributed to this run.

**Exit 0, 27/27 stages passed, zero failures or timeouts, 189 seconds
elapsed**. All corrected ordinary-artifact holds, Go sums, Ruby lock,
Actions history, public shadow, pinned manager/policy comparisons, both
SHA-1 and SHA-256 branch paths and the final public performance budget
passed. All individual stage deadlines remained 600 seconds; no stage
was removed or made optional. The performance stage is a local budget
check during regular shared work, not an isolated paired speed comparison.

| Evidence | SHA-256 |
| --- | --- |
| Exact optimized native executable | `9bda08bd7f724722353dd4a6b8f8ae9051863b5a6e45cec7bdfd8ad55597f81f` |
| Exact native Actions history helper | `16ba1b9ffd7f85facd4a63375400831f6cc9c7853404c887bedbc41a2501eb3d` |
| [Raw validated replay result](recovery-evidence/44435f8-optimized-public-replay.json) | `59fa46c6e7d1a065aa59416dcd8cc59c61f50ce56bf2564de24cdc7914acbdcc` |
| [Original ordered public stage outcomes](recovery-evidence/44435f8-optimized-public-replay-stages.txt) | `2d3e2133f66c83ee04dcaffe1c70ad918ce3a0f702e8bb3edbf8cd6221f440e5` |

This closes the timed-out final stage as separately verified local
engineering evidence for the exact optimized build and corrected driver.
It does not turn an older hosted Reference failure or a terminated
monolithic invocation into a hosted success; the new main/reference
workflow and candidate architecture checks remain distinct.

### Sixth continuation exact optimized final public replay

The exact native release and same-source Actions helper from fixed
production/driver checkout
`f81676ba8b53bce4eb5e751636441ee5020374fbff19755379338e7235b95783`
were independently replayed through the unchanged public driver
(SHA-256 `2ef5c48872722e1ceb55124984cb2d156e7f3fbdd8899b67c340c765cc54b218`).
Both executables retained their explicitly supplied approved digests.
The same previously verified pinned Renovate revision
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, source archive, staged public
and npm corpus, exact stage roster and 600-second per-stage time limits
were preserved. Node 24.22.3, Python 3.13.5 and isolated system Git 2.47.3
were used for this actual comparison. No setup stage or guard was
relaxed, and no external registry or SCM publication occurred.

**Exit 0, 27/27 stages passed in 229 seconds**, including the paired
Go/Ruby/Cargo/public/npm graphs, same-source Actions helper, manager and
policy scopes, both SHA-1 and SHA-256 branch replays and the final
native public resource-budget check. No stage failed or timed out.
The run occurred during normal cooperating builds, not the separately
coordinated quiet performance window; its elapsed time should not be
used as an apples-to-apples throughput difference from wave five.

| Input / evidence | SHA-256 |
| --- | --- |
| Actual optimized native executable | `ab5962d2c5df9e493a2f6a28273d93733b9c79644cd95bf9fc914f4a110eeca9` |
| Same-build Actions history helper | `7e81ebe4e12e373b9b203cb784761bc641b661800a4fca18103e48d357d0d82c` |
| [Original validated replay JSON](recovery-evidence/f81676ba-optimized-public-replay.json) | `52cbcba7b8de4b99a463f71ff5de8687ac3dbb3aef77207ea8ffef22910ea2c1` |
| [Ordered original public stage outcomes](recovery-evidence/f81676ba-optimized-public-replay-stages.txt) | `2d3e2133f66c83ee04dcaffe1c70ad918ce3a0f702e8bb3edbf8cd6221f440e5` |

This is exact optimized local evidence, distinct from a new remotely
hosted Reference or architecture-candidate run, and from full actual
production registry/worker/SCM operation. The final `public_performance`
stage measures the native planner against its absolute resource budgets;
it does not time an actual upstream Renovate runtime and should not be
reported as a true upstream performance comparison.

### Exact optimized wave-five to wave-six actual package recovery

Five complete native package restart/rollback cycles used the previously
verified independent preview source
`44435f8eee7ed65c37cb8a923cd89e4f82ae4ab888601b672209d3f6e7926d74`
and the exact sixth-generation optimized source
`f81676ba8b53bce4eb5e751636441ee5020374fbff19755379338e7235b95783`.
Each independently approved unsigned archive was checked using its own
verified Git object metadata, not the other revision's mutable documents.

| Item | Previous | Candidate |
| --- | --- | --- |
| Archive SHA-256 | `e7be4ae9caddd1fa65ef65d9ab8b1131769c187e25c8ad0ad6060af239c81c84` | `7b8d4c4ecb06fa632ae429a0b36945f91504a8edd64de2174bbff5a6532c8cd3` |
| Executable SHA-256 | `9bda08bd7f724722353dd4a6b8f8ae9051863b5a6e45cec7bdfd8ad55597f81f` | `ab5962d2c5df9e493a2f6a28273d93733b9c79644cd95bf9fc914f4a110eeca9` |

The same pinned 16-case public pair commitment
`1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be`
was replayed in fresh disposable installations. Both receipts again
recorded x86-64, required GLIBC maximum 2.39, no DT_RELR requirement and
common SBOM SHA-256
`1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`.
The first local invocation stopped during receipt setup because `rustc`
was absent from the default PATH, before any paired recovery operation.
The diagnostic was reproduced and the normal fixed official Rust
1.101.0 toolchain environment supplied; no receipt, archive or recovery
check was bypassed.

The corrected actual run completed all five cycles (31 seconds, exit 0)
with 240 fresh planners, 80 exact upgrade plus 80 exact rollback
reports, ten exact overlaps and 15 verified selectors. Descriptor count
remained four; the repeated driver found no remaining direct children.
The separate scratch parent was empty after completion and the original
source Git objects and both archive SHA-256 values were rechecked
unchanged. [Raw verified result](recovery-evidence/wave5-wave6-recovery-5cycles.json)
SHA-256 `305fc34524da03fefa7b1363cbc1e6ed17ad43684964ee9ca4ab6afa413b2302`.
Median full cycle 5,583.809 ms, maximum 7,288.718 ms: this is functional
recovery under shared work, not a quiet performance comparison or a
claim about signing, arm64 or production rollout.

### Fifth continuation main hosted results and the two distinct remaining failures

The exact fifth-continuation candidate `dec3952b87329165a1797f43305807dd8c510a98feb404c8ff00ad348aae3eb3`
was fast-forwarded to main after candidate CI and separately completed
local Reference evidence. Its main [CI #220](https://github.com/mkusaka/renovo/actions/runs/52991665526)
actually completed **success** on both test and SCM-observation jobs.
The test job passed 1,672/1,672 Nextest (34 documented skips), 842/842
Python cases and the hosted native preview/worker/isolation checks.
The x86-64 hosted CI interruption report again matched archive
`4802b5c5a3c419530332243b214b5c93b7c8a3fb0f951ef966f9dcfc1deed382`,
binary `37c9f8bb5700a561afdf5f2865729b2b6fd4e5c498259c4278a7ceadd7bea906`,
wrong-pin refusal, exit 72, exact restoration, idempotent no-second-rename
and source unchanged, as in the separate successful candidate CI #219.
The actual main SCM observation succeeded; branch-only skip above is
not counted as equivalent evidence.

[Native preview #77](https://github.com/mkusaka/renovo/actions/runs/52991665671)
was **failure overall**. Its x86-64 build job passed all 1,672 Nextest
cases (34 skips), 842 Python cases and the actual native package
interruption check with archive SHA-256
`b2a1aa909f0763ac2e9c1e7806b7630e5f59e232df48036d721dd4262d784af0`,
binary `bcf103725cddb81b8f984caf1239820b35d9a03a5e47d8c7123ac54b261a3312`,
common SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`,
exact mixed report `f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`.
The ARM64 job [164075517739](https://github.com/mkusaka/renovo/actions/runs/52991665671/job/164075517739)
failed at Nextest: `pip_hash_set::canonical_package_identity_preserves_display_and_exact_non_target_bytes`,
`tests/pip_hash_set.rs:36`, explicitly a `BrokenPipe` from writing to the
child's stdin. It ran 1,098 passing cases, one failed, 573 not run and
34 skips. ARM64 preview packaging/receipt, and downstream review, attest,
verify and verify-pair jobs did not establish success in this run.

The deliberately unavailable `branch-pip-hash-set` CLI command rejects
with the usage diagnostic before reading stdin. Actual fixed native
wave-five and wave-six x86-64 executables independently reproduced the
old test writer's race when the rejecting child had already exited
(the original synthetic request is 9,369 wire bytes). Sending null
stdin to that unavailable command, and requiring exact exit 1, empty
stdout, the exact usage stderr and no local writes, passed both actual
executables. The test-only correction at
`952b48ca6c320e51d1f69f7d564d2c40e3689aad4150558a5aa230f2b5c6c35c`
(`tests/pip_hash_set.rs` SHA-256
`e057bfe2861957fd87978a0833b1330fa7e75b7ccc703919d831e03357d4e064`)
branches only that deliberately unavailable-command test through null
stdin; actual verify and legacy request helpers still require the full
write to succeed and the rest of the test retains the empty private
root assertion. Exact source targeted official Rust 1.101.0 / Nextest
0.9.155 passed all four `pip_hash_set` cases and the targeted Clippy
with warnings denied, as well as rustfmt/diff checks. This is verified
local x86-64 correction evidence, not evidence of a successful ARM64
rerun or a published pair.

[Reference #81](https://github.com/mkusaka/renovo/actions/runs/52991665845)
was **failure overall on compare only**. Its actual verify job passed
19 independent SMT models (204 obligations, 125 controls), 22 Kani
harness successes including the preallocated path, 14 Verus proofs
with zero errors, Loom's 8,465 dispatcher/refund + 378 shared CAS
histories and three covered Miri tests in each of three runs. Coverage
passed at lines 92.73% (52,386/56,494), functions 94.23% (4,846/5,143),
regions 89.81% (65,431/72,851), above respective 85/85/80 floors.
The three bounded fuzzy campaigns passed 265,537, 862,149 and 336,427
executions respectively, each in 91 observed seconds on that runner.
The upstream surveillance job was intentionally skipped on the push.

The actual compare job [164075517769](https://github.com/mkusaka/renovo/actions/runs/52991665845/job/164075517769)
ran the complete final public stage and reported **27/27 passed, no
failures**, using its own exact hosted binary SHA-256
`8857774cc40a386073f8e79ae74b11cff11f10090640fc9fd431f97b49ce5a54`
and matched helper
`e61efc75256333ace323a5ee25829034b6fcdff625e098fbb9aa70c297fafc46`.
The [actual recorded public summary](recovery-evidence/dec3952-hosted-reference-81-public-replay.json)
SHA-256 `ce8f127b7cb2098db31cadfbf640b2470dc5937fa9e7ebde881c78174f7c8344`
separately establishes the earlier public artifact/Go/Ruby replay repair
on the hosted reference job, not just local evidence. The only named
compare failure was `ecosystem_literal_more_oracle.py`, **phase 1 case 22**
(the first pinned upstream Maven capture, `example:fixture` 1.2.3 with
synthetic 1.2.3/1.2.4/1.3.0/2.0.0 releases). This is the upstream capture,
not the native comparison phase. Hosted Node 24.22.3 and pnpm 11.29.1
were the same versions as the separately passing local reference; the
actual failure remains open until the deterministic upstream fixture
correction is verified, not converted to success by the other gates.

### Direct hosted confirmation of the isolated ARM and Maven repairs

The independent repair main revision
`0a020ec5bb201265262bb28759f61500bd8ae41b08fc204e35bb42b8b5a9f604`
completed all three directly observed hosted engineering workflows:

* [CI #221](https://github.com/mkusaka/renovo/actions/runs/52995242820):
  test and SCM observation both passed; 1,672/1,672 Rust cases plus 34
  documented skips, 843/843 Python cases, native CI package/recovery and
  worker gates. The previously failing canonical Pip hash-set test
  passed, and its full-input verify controls remained unchanged.
* [Native candidate #78](https://github.com/mkusaka/renovo/actions/runs/52995242831):
  **both x86-64 and ARM64 actual build jobs succeeded**, each 1,672/1,672
  Nextest plus 34 skips, and 843 Python cases. The previously failing
  ARM64 `canonical_package_identity_preserves_display_and_exact_non_target_bytes`
  actually passed (0.024 s). Both native artifacts then passed the
  actual interruption/restoration checks with exit 72, wrong-pin
  refusal, original source unchanged, restore true and no retry rename.
  Review, attest, verify and verify-pair jobs were conditionally skipped;
  the successful engineering workflow is not a claim that external
  promotion or signature actions ran.
* [Reference #82](https://github.com/mkusaka/renovo/actions/runs/52995242812):
  verify, coverage, fuzz and compare all passed. The [actual repaired
  Maven upstream capture](recovery-evidence/0a020ec5-hosted-reference-82-maven.json)
  returned exactly `upstream=54`, `maven_pom_controls=3`, `native=104`,
  pinned Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`. This
  directly resolves the prior hosted phase-1 case-22 fixture mismatch.
  The [actual final public replay](recovery-evidence/0a020ec5-hosted-reference-82-public-replay.json)
  returned all 27 stages green, no failures, on the exact same hosted
  binary/helper hashes as the earlier Reference public-stage success.
  Upstream observation was intentionally skipped on push.

| Hosted native recovery | Archive SHA-256 | Executable SHA-256 | Recovery evidence SHA-256 |
| --- | --- | --- | --- |
| [ARM64 actual job](https://github.com/mkusaka/renovo/actions/runs/52995242831/job/164087641484) | `638b85a4e236760db56154cc877f567e7ea2c6ced1f7fa0a9aee3c20f796c17e` | `d0ab35e5b425b7ca2b27cdcd9debaa53c47aa4d2990526fb453ace80f80ca229` | [4877df20d12ba7a51e7925a5a5eea78f01b780b77ea0b55bc9b44fcc25947e86](recovery-evidence/0a020ec5-hosted-candidate-78-arm-recovery.json) |
| [x86-64 actual job](https://github.com/mkusaka/renovo/actions/runs/52995242831/job/164087641998) | `b2a1aa909f0763ac2e9c1e7806b7630e5f59e232df48036d721dd4262d784af0` | `bcf103725cddb81b8f984caf1239820b35d9a03a5e47d8c7123ac54b261a3312` | [46b9fc5b27f4417cdefdcfe4a498c17d28d1e0778c49ff50f3eee575f62a47a4](recovery-evidence/0a020ec5-hosted-candidate-78-x64-recovery.json) |

Both actual architecture receipts agree on the common SBOM
`1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`
and exact mixed-report SHA-256
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`.
Reference raw Maven and final public summaries SHA-256
`600de70743c53391c2e40079d8b96132169ec0faff9628f7dc0a8dec41f2bdaa`
and `ce8f127b7cb2098db31cadfbf640b2470dc5937fa9e7ebde881c78174f7c8344`.
The original failures remain recorded facts, now directly corrected on
this exact repair source; local-only repair evidence is no longer the
sole basis for judging these two issues.

The independent sixth-continuation branch candidate
`ba91267d26f77b20c57ec134183130026c13e1dbb3ff8e28d41663306bb94360`
subsequently completed [CI #222](https://github.com/mkusaka/renovo/actions/runs/52995582373)
with 1,712/1,712 Nextest plus 34 documented skips and 848 Python cases,
including the repaired Pip hash-set test. Its actual hosted x86-64
archive `82141585fe551480519c4399048d0c32570208ab4bc1a2dec15d517ff2268f0c`
and binary `f9a7f6cd5d103cb82c55402e191880810f3ed9668e3de95f7d11ee34dfd82453`
completed the same actual interrupted package, wrong-pin refusal,
exact restoration and unchanged-source/no-second-rename check.
[Raw branch recovery evidence](recovery-evidence/ba91267d-hosted-ci-222-recovery.json)
SHA-256 `876d7de0b69b0387974fa1566320282f955bf9f1a74dfcdca9d5e58490f24ee5`.
SCM observation intentionally skipped on the branch; this is not yet
main/architecture/Reference evidence for that larger sixth source, and
neither repair nor branch results are production promotion authority.

### Exact sixth-continuation main, all hosted run classes

The earlier independent sixth candidate `ba91267d26f77b20c57ec134183130026c13e1dbb3ff8e28d41663306bb94360`
was subsequently fast-forwarded to main and read back at that exact
commit. As of 2026-12-31 16:22 UTC, all three newly triggered hosted
workflows had actually completed successfully, including main SCM
observation and the previously repaired Maven and ARM cases. This is
direct current-main evidence, not a replay of the candidate's green
status or a claim that unrun future commits passed.

| Hosted main run | Observed result |
|---|---|
| [CI #223](https://github.com/mkusaka/renovo/actions/runs/52997069561) | test and SCM observation passed; 1,712/1,712 Nextest, 34 documented skips; 848 Python, offline workers/cgroup, path-remapped preview and interrupted actual package |
| [Native candidate #79](https://github.com/mkusaka/renovo/actions/runs/52997069489) | aarch64 and x86-64 native builds passed, each 1,712/1,712 +34 and Python848; subsequent production review/attestation/verify/verify-pair intentionally skipped |
| [Reference #83](https://github.com/mkusaka/renovo/actions/runs/52997069452) | verify, coverage, compare and fuzz passed; separate external upstream credential step skipped |

Both native architecture package jobs ran the actual release recovery
check against their own exact archive and executable, not the x86-only
local rehearsal:

| Architecture | Archive SHA-256 | Executable SHA-256 |
|---|---|---|
| aarch64 | `c7dea02bdb2465c3fd894bb44589899c9b9f22f089b1f1f5627080042abb2c8a` | `49e62b32c0f2f1782e8b0fe3f8c72ad941fcdfdbd70674bbf29917bbe5ec6235` |
| x86-64 | `707896d3fd90d7f77f639625204b2d7c2e5d2fc3da4e693298e4bec33a562bb0` | `5f7366329a8f732ed4d4ae89f5ee802c81092180f23cd0b84317b7239cace560` |

Both reported interrupted exit72, restored true, wrong pin refused,
unchanged source, retry rename false, exact mixed-report SHA-256
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`
and common canonical SBOM `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40`.
CI's separate archived artifact also completed actual recovery with the
same mixed report/SBOM and the previous sixth-branch archive/executable
hashes. Reference actual pinned-source compare included Maven upstream54,
POM controls3, native104 and exact public replay **27/27, failures={}**.
Verify independently reported 22 models, 271 unsatisfiable obligations,
154 satisfiable controls, 25 Kani successful harnesses including the
configured preallocation proofs, Verus14 verified/0 errors, and three
Miri checks each with 3 passing tests. Coverage was lines 91.63%,
functions 93.00%, regions 88.97% (thresholds 85/85/80%). Three fuzz
lanes each completed 91 seconds (459,846; 1,555,543; 543,064 iterations).

[Raw extracted run/arch/reference evidence](recovery-evidence/ba91267d-hosted-main-all-gates.json)
SHA-256 `efe944fd0e3c1e7cde0e0d2f38780c2b1b4e8417f4100a196cb6ea1288f4ae6f`.
Hosted successful native recovery is not actual approval, external
signature verification, release distribution or production writes.
No such boundary is weakened by these successful tests.

### Subsequent isolated Elm/Unity candidate

The exact independent candidate
`4b6523b8b4be875defd71ab42607c0202075e2fcc87283ec9c96edd9c644984e`
completed [hosted branch CI #224](https://github.com/mkusaka/renovo/actions/runs/52997672876)
with actual 1,720/1,720 Nextest (34 documented skips), Python848,
rootless worker gates and interrupted x86-64 package recovery. Archive
`cadb3b67655675d83f8896c6902bc92eaa41686e5b273f3fc6dea61759b3cb5d`,
executable `a5e32480d75d5a9d727e0e0cbd25d67cd2f894c84f98bd15d878afe0cf6bbe00`,
exit72/restored/wrong-pin refusal/unchanged source/no retry rename and
same mixed report/common SBOM. Actual 1,024-update npm worker reported
44,634,112 B peak / 268,435,456 B cap. [Raw extracted branch evidence](recovery-evidence/4b6523b8-hosted-ci-224-recovery.json)
SHA-256 `5e86c2520ee930c7251f53533669e1aeda90c7df370e6904cd083eda551b6c0a`.
After branch actual green, normal fast-forward to main was read back
at this exact source on 2026-12-31 16:28 UTC. Newly triggered
[main CI #226](https://github.com/mkusaka/renovo/actions/runs/52999684718),
[native candidates #80](https://github.com/mkusaka/renovo/actions/runs/52999684768),
[Reference #84](https://github.com/mkusaka/renovo/actions/runs/52999684737)
were still running at this observation; branch results do not stand in
for their pending architecture, main SCM or full upstream comparisons.

### Subsequent composite candidate and the prior main overlap

The prior Elm/Unity source `4b6523b8b4be875defd71ab42607c0202075e2fcc87283ec9c96edd9c644984e`
then actually completed main **CI #226** and both native candidate
**#80** architecture jobs: each 1,720/1,720 Nextest (34 documented
skips) and Python848; main SCM observation passed. Main CI reproduced
its earlier branch package/evidence hashes. Native aarch64 archive
`fee6353b6a7f14f1d4845425d965f172c8b96f92993ea02269d5d13feb85f5e9`,
executable `d016c148c980b8ad78d562d76968b868a6506799d304cf5d6e93a71700d691c8`,
native x86-64 archive
`c6d9d1338698c2d5ff6f10774041a3bf55c4074909d6dfb58893c5273b022c65`,
executable `7c3fa73969a3d951479b1b4af7755d4785b26539e8efd029a0c1176afafae599`,
all actually completed exit72, exact restoration, wrong-pin refusal,
unchanged source, no retry rename and shared canonical SBOM. Subsequent
external production review/attest/verify/verify-pair were skipped.

Prior Elm main Reference #84 verified (22 models,25 Kani, Verus14/0)
and coverage passed (lines91.68%, functions93.05%, regions88.99%).
The actual pinned Maven upstream54/POM controls3/native104 comparison
also appeared before 16:37:48 UTC, but the final public replay result
was not issued. The next-main workflow concurrency canceled compare and
fuzz at that time. Fuzz had completed two 91-second lanes (279,500 and
849,515 iterations); a third wasn't complete. Treat both canceled jobs
as **incomplete**, not green and not an actual test assertion failure.
No final all-Reference success is inferred for this intermediate main.

Independent composite candidate
`0257e661ff3d93192ee70dbf87245ecfe607d4eec0f1a48c27ee1e42edf80429`
completed [branch CI #225](https://github.com/mkusaka/renovo/actions/runs/52998961011)
actual 1,731/1,731 Nextest +34 documented skips, Python850 and actual
package recovery with archive
`7fa98cfb19e848bd9e5432c69125a26a1b2b96abbd066a3e8cc6fff55d18531a`,
executable `7b557b4f8be7d83687cd039951f6e1cb0ac597adee881d1605bf7280b820488e`,
exit72/restored/wrong-pin refusal/source unchanged/retry rename false
and the same mixed report/common canonical SBOM. This source was
subsequently normal-FF/read back exactly on main at 16:37 UTC.
New [main CI #229](https://github.com/mkusaka/renovo/actions/runs/53001037713),
[native #81](https://github.com/mkusaka/renovo/actions/runs/53001037704),
[Reference #85](https://github.com/mkusaka/renovo/actions/runs/53001037737)
were started/queued; their own results remain separately pending.

[Extracted actual composite/previous-main run and recovery JSON](recovery-evidence/0257e661-hosted-ci-225-and-previous-main.json)
SHA-256 `9b70d57e98e0054c0c389dcf92bcb587cb69a04cfb25ce6478459c0d7b845480`.
### Latest integrated read-only public shadow: 30 paced passes

Exact optimized local source
`0db511b94dfb25358bcdb0ee65ab2c68f0b4397b1ca0ad89491e6864721e6a26`
(tree `4e1400f12922c39c3007c2a61271bd1b9d5d05a53a2951eec128c9be7290d32b`;
remote corresponding candidate `bec0f2e20b61af783eac78f6b06496e33bf3215d289ff8fedcb22a1698b0f25b`).
Immutable official optimized binary SHA-256
`c5628edbf92aa0283f203334a21a131f5ecf59f5b2db03ceb7dd511cd4c10c39`;
`public_shadow_soak.py` SHA-256
`886c5a746d64781fd957ee5aa66846b71365568015e826e4c6f3989f3984668a`.
Frozen independently exported public 16-pair commitment
`1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be`.

Command used exactly 30 passes, 20 seconds between each paced start,
parent RSS ceiling 65,536 KiB. Actual local start `2026-12-31T20:21:00Z`,
end `20:31:01Z`, exit0, 600.051 elapsed seconds. **480 cases, zero errors**,
all expected plan/report comparisons, actual commitment checks before and
after passes, baseline four parent descriptors with delta0, no remaining
direct children. Parent peak 20,136 KiB below explicit ceiling; max observed
child peak RSS 20,096 KiB (includes launch controls, not cgroups). The
[raw result](recovery-evidence/ac16-integrated-soak-0db511.json) SHA-256
`26ae2256a4fd73156b1777867296e2d7599d8e99c0a10106178657a35c585f4f`
retains timings only as diagnostic observations: this ran under coordinated
shared host E/C/A correctness work, not a quiet performance comparison.
The audited input/report pairs were frozen and public; no external registry,
real credentials, SCM writes or actual deployment action. This is one
repeatable AC-16 evidence item, not closure of all runtime lost-response,
resource-exhaustion and connected-worker recovery criteria.
