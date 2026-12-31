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
