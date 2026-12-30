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
