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

If rollback also fails, staging remains in a private directory beneath the
output directory. When replacing an existing pair, that directory holds
`previous.tar.gz`. Stop callers from using the output and compare the
saved archive's SHA-256 to the existing `SHA256SUMS` and to any independently
reviewed digest. Only after both available checks agree, restore the saved
archive under the canonical name and run the checksum check again.

```sh
sha256sum "$STAGED_PREVIOUS"
mv -T -- "$STAGED_PREVIOUS" "$DIST/renovo.tar.gz"
(cd "$DIST" && sha256sum -c SHA256SUMS)
```

Use these commands from a trusted operator shell after confirming that
`STAGED_PREVIOUS` identifies the saved archive from the failed build.
For an ambiguous first build or a missing trusted prior archive, set
`--out` to a fresh directory and verify the regenerated pair. If the
preview was signed, recover the original authenticated archive. A
regenerated pair requires independent verification.

This is exception recovery. The archive and manifest require separate
renames, so a concurrent reader or unexpected process loss can still
leave a mismatched pair. Check both files before using them.

```sh
PYTHONPATH=scripts python3 -B -m unittest test_package
```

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
It can be combined with `--overlap`. Both packages must match the current
checkout's README, license and lock inventory. Keep the original compiler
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
verification on that runner.
