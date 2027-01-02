# Preview packaging and rollback

Build on Linux with the release profile, locked dependencies and mold. Remap source and Cargo paths at compile time using the CI settings. Run `python3 scripts/package.py` from the repository root. It writes a deterministic tarball for the supplied binary and a SHA-256 manifest under the target distribution directory. The archive includes a CycloneDX 1.5 inventory of registry entries in the workspace lockfile. This conservative inventory includes build and target dependencies. It does not establish linked-code composition or include operating-system tools.

Use a private output directory with one packaging writer. If either output already exists, the previous archive and manifest must be a complete, matching pair. See the [package recovery procedure](recovery.md#recover-a-package-pair-after-replacement-fails) after a failed replacement.

Verify the manifest against an independently authenticated copy before extraction. Re-run the mixed and provider matrix plans using the extracted binary. Compare the reports with the reviewed baseline. Treat local checksums as corruption detection only. No artifact from this process alone is signed or authorized for release.

Keep the previous verified build, configuration, preset versions and tool image IDs together. Start in read-only shadow mode. Require equal plan groups and diagnostics, correct isolation and bounded resource consumption. Stop dispatch on unexpected differences, revoke outstanding grants and verify cleanup. Restore the previous build with the matching policy snapshot. Reconcile existing PRs and staged refs before resuming writes. Never automatically delete a divergent branch.

Production promotion still requires an independently verified signing identity, dependency review, runtime tests on supported machines and observed shadow runs. The preview packaging step does not publish a release.

## Attestation rehearsal

Packaging, workflow and dependency changes on main run both native build and rehearsal jobs with read-only permissions. Only manual dispatch from main enables artifact upload, signing and provenance verification. Its build job has read-only repository access and packages separate Linux x86-64 and AArch64 previews on native runners for seven days. The separate attestation job downloads only the archive and checksum, verifies them and signs build provenance using GitHub OIDC. It has no checkout step and runs no project binary. Verify the downloaded archive with `gh attestation verify renovo.tar.gz --repo mkusaka/renovo`, inspect the source commit and workflow, then check the checksum. A configured workflow alone supplies no attestation. It does not publish a GitHub Release or a crate.

## Shadow checks

Activation's shadow gate runs the same bare `plan` command as the
standalone shadow check. For exact stable npm declarations in
`dependencies` or `devDependencies`, an explicit top-level
`timestamp-optional` policy can now produce a proposal for a candidate
whose publication timestamp is absent. A supplied timestamp still has
to meet the configured age threshold. Other planning scopes remain
outside this optional mode.

A shadow pass still requires an independently reviewed corpus digest,
a reference capture bound to the snapshot bytes and the reviewed
Renovate revision, matching updates and diagnostics, repeatable reports,
and adherence to the approved resource budgets. If the expected result
changes for an optional-timestamp snapshot, review the missing-timestamp
case and its reference output before approving the new corpus. Keep a
required-mode control in the corpus when deployment policy requires
holds on undated candidates.

This changes which read-only plans the shadow gate can validate.
Migration, plan evidence, patch and publication still take the strict
configuration path. Signed archive verification, sandbox validation,
and the approvals for activation and promotion still apply.

`python3 -B scripts/shadow.py fixtures/oracle --max-rss-kib 65536 --max-median-ms 2000` exercises the retained synthetic grouping capture on Linux. These generous budgets catch gross regressions. Set deployment budgets from production measurements. Pair every NAME.snapshot.json with NAME.reference.json as described in the oracle guide. Keep the files on a trusted volume outside the checkout. Run with a read-only service identity and no credentials. The script verifies snapshot provenance, reference revision, normalized updates, diagnostics, repeatability, child RSS and median wall time. It reports only numeric case IDs, counts and measurements. Exit 1 blocks promotion on any mismatch, warning or budget breach. Exit 2 signals missing evidence or execution errors.

A shadow corpus may use public inputs. The
[public export](../scripts/public_shadow_export.py) captures 16 pairs
from four public npm histories using pinned Renovate. It exercises the
same rollout validator. Review whether the managers, repository sizes,
release patterns and contention represent the intended deployment.
Use independently reviewed limits for that environment. Keep sensitive
inputs outside the repository and publish only aggregate results.

Add `--observe-overlap` to the standalone shadow command to sample RSS and
PSS while four copies of each accepted plan run together. Each copy must
reproduce the serial report bytes within 16 MiB. The sampler hashes output
from bounded pipes and stops the batch if any report exceeds that limit.
The runner uses Linux
`/proc/PID/smaps_rollup` and reports the planner count, complete sweep
count and largest sampled RSS and PSS sums inside each case's overlap record.
Very short plans may yield no complete sweep and cause exit 2. Sampling
can miss brief peaks. The hosted reference run uses
`--observe-overlap-if-available` on its reviewed public pairs. When all four
reports match but no sweep completes, it records `complete_sweeps: 0`
without RSS or PSS estimates. Report drift and execution failures still
fail the comparison. The optional `--max-total-kib` continues to gate
the sum of four individual child RSS peaks. Activation uses its existing
serial shadow gate.

Each architecture verification job downloads a fresh copy on a GitHub-hosted runner
with read-only access. It checks the signer workflow, source commit, main
ref and SLSA provenance predicate using GitHub CLI. Four attempts allow for
attestation indexing. A missing claim or mismatched digest blocks the job.
No code from the archive runs in either the signing or verification job.
When reviewing a downloaded candidate, set REVISION to the independently
reviewed main commit and reproduce the check with a current GitHub CLI.

```sh
gh attestation verify renovo.tar.gz --repo mkusaka/renovo \
  --signer-workflow mkusaka/renovo/.github/workflows/candidate.yml \
  --source-digest "${REVISION:?}" --source-ref refs/heads/main \
  --predicate-type https://slsa.dev/provenance/v1 --deny-self-hosted-runners
```

Both CI and the candidate build run `python3 -B scripts/verify_preview.py`
before extraction. It checks the digest manifest, the requested 64-bit little-endian ELF machine type,
the absence of checkout, home, Cargo and sysroot prefixes in all four
payloads, the exact set of regular members with empty textual owner and group,
file permissions, sizes, timestamps and contents, including a freshly
computed lock inventory. This check assumes a trusted local checkout and
build output. The separate signature check authenticates the downloaded
candidate against an independently reviewed revision.

Both preview and paired verification accept a single gzip member with
zero modification time, no optional fields and the packager's OS marker.
In particular, an outer filename or comment can disclose build metadata
even when the inner tar headers are clean. The reader checks the gzip
checksum and size and rejects extra members and trailing padding, including
cases where ordinary gzip decoding produces exactly the expected tar bytes.
It bounds each decompression step to 64 KiB. A matching checksum manifest
alone cannot override these checks.

On success the preview CLI emits one JSON record with `schema` set to 1,
`arch`, `archive_sha256`, `binary_sha256` and `sbom_sha256`. The archive
digest covers the compressed bytes checked against `SHA256SUMS`. The
other two digests cover the exact `renovo` and `bom.cdx.json` member bytes
read during verification. A rejected preview emits no digest record.
An ordinary push can therefore record these measurements without
uploading the archives. These digests alone do not authenticate the build.

Download each candidate into a separate clean directory. Both artifacts
contain the same archive basename. The artifact labels are
`renovo-linux-x86_64` and `renovo-linux-aarch64`. Each matrix member
must complete its own native tests, binary comparison, signing and
verification. A successful x86-64 build cannot establish ARM compatibility.
The synthetic header tests exercise both architecture checks on a single
machine. They cannot stand in for an ARM execution result.

## Local promotion rehearsal

After verifying the archive, run `python3 -B scripts/rehearse.py --binary unpack/renovo`
from the repository root. The check initializes a fresh Git repository with
only synthetic npm inputs, replays one approved request and checks its tree.
It requires a wrong-tree inspection and a mismatched rollback to fail.
It withdraws and restores the exact commit in both Git object formats.
It then conditionally removes its own disposable test ref and verifies the
original HEAD, index bytes and working files. CI runs this with the extracted
executable. No remote or user repository is configured for this exercise.
A successful rehearsal does not test network interruption or authorize a
remote rollback.

Before flattening an update group for comparison, the shadow check verifies
that each manager and manifest parent has exactly one job, every update
belongs to that job and no extra job fields are present. A matching list
of package versions cannot compensate for an incorrect job boundary.

The reference check additionally passes the public picocolors fixture
archive to the rehearsal with `--archive`. Python checks its SHA-512
against the recorded receipt before the supervisor rechecks the same
bytes in `branch-npm-verified`. Neither step extracts the package. A
missing archive must fail before the rehearsal observes any local ref.

## Review a signed pair

Download both artifacts into a private directory outside the trusted,
clean checkout. Use the directory names shown above. Set REVISION to the
independently reviewed full 40- or 64-character Git commit. Run this from the
root of that checkout with a trusted GitHub CLI on PATH.

```sh
python3 -B scripts/verify_candidates.py "${CANDIDATES:?}" "${REVISION:?}"
```

The verifier refuses a dirty checkout or a different HEAD. Use a stable,
private input tree with no symbolic links in the directory paths or file
names. Both `renovo.tar.gz` and `SHA256SUMS` must be nonempty regular files
for each architecture. The compressed archive limit is 64 MiB and the
checksum file limit is 256 bytes. Before the first attestation request
the verifier copies both archives, reads both manifests and closes the
source descriptors. It does not reopen the supplied artifact paths.
For each target it verifies a private copy with GitHub CLI, then checks the checksum, ELF
architecture, archive membership, README, license and lock inventory.
It never runs either candidate. Only a complete pair produces a digest
report. Compare these exact SHA-256 values to the bytes selected for
deployment. Signature checks bind the archive to the builder and revision.
Reproducing the binary from source remains a separate check. The local
unit tests simulate GitHub CLI responses and cannot prove a real signature.

The CycloneDX inventory assigns a package URL as the unique component
reference and resolves every Cargo.lock dependency to one such reference.
Ambiguous, missing and duplicate edges stop packaging. The graph includes
development and target-specific dependencies in the lockfile. It cannot
identify which code the linker retained in a particular binary.

### Dependency metadata review

Run `python3 -B scripts/dependency_review.py` at the workspace root.
For an intentional upgrade, compare the output of the same command with
`--print` against the [snapshot](../fixtures/dependency-licenses.json).
The same check reads the separate locked fuzz workspace. Use
`--print-fuzz` to review its [delta](../fixtures/fuzz-dependency-licenses.json).
A shared crate version must have identical checksums and declarations
in both workspaces. The delta records both additional and absent versions.
The production SBOM continues to use only the product lockfile.

Review new registry identities, crate checksums and declared license changes
before replacing the snapshot. This check excludes local metadata paths and
does not establish license compliance or the trustworthiness of a dependency.

### Offline ELF requirements

On Linux with system GNU readelf, inspect a local candidate with
`python3 -B scripts/abi.py --binary target/release/renovo`. The standalone
report includes `arch` (`x86_64` or `aarch64`) and `glibc_max`, the
highest numeric GLIBC version recorded in the dynamic version requirements.
The separate boolean `requires_dt_relr` records the GLIBC_ABI_DT_RELR marker.
The tool reads a regular ELF64 file without executing it. It does not use
`ldd`. It limits inputs to 128 MiB and readelf output to 4 MiB, with a
10-second inspection timeout. It requires Linux procfs and rejects
symlinks, unsupported machines, absent numeric requirements and unknown
GLIBC version labels. Failures report a fixed message without file paths.

Use the report to flag possible mismatches with the intended runtime.
The lockfile covers packages for other targets as well. Neither the
inventory nor this report proves which dependencies were linked, that
the target loader and shared libraries are present, or that the binary
runs on a particular distribution or CPU. Verify each actual release
binary on its target. Candidate builds log this report after comparing the extracted executable.
The report remains outside the package.

### Check the toolchain path separately

The first local optimized replay removed the checkout and home prefixes,
but an independently installed Rust toolchain still left 25 source paths
in the executable. That archive was withheld. Remap the compiler sysroot
explicitly after any broader prefix and check both the configured and
resolved paths of the toolchain, Cargo home, user home and checkout.
The commands below use the active Rust toolchain and directories without spaces.

```sh
sysroot=$(rustc --print sysroot)
export RUSTFLAGS="-C link-arg=-fuse-ld=mold --remap-path-prefix=$PWD=. --remap-path-prefix=$HOME=builder --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$sysroot=rust-sysroot"
cargo build --release --locked
python3 -B scripts/package.py
python3 -B scripts/verify_preview.py
```

### Signed pair in the candidate workflow

After both per-architecture attestation checks finish, the manual main
workflow downloads both artifacts outside a fresh checkout and runs the
same pair verifier with read-only permissions. Its summary includes
the source revision, both archive digests and the shared signing run
ID and attempt on success. This step does
not run either binary or promote anything. Push validation does not request
an identity token or create public attestations. A green push is therefore
insufficient for promotion.

### Matching signing invocations

Each verification uses [GitHub CLI JSON output](https://cli.github.com/manual/gh_attestation_verify)
with the repository, signer workflow, revision, main ref, SLSA predicate
type and GitHub-hosted runner restrictions. The
[CLI result type](https://github.com/cli/cli/blob/960767c64680acbbe65c36e9c5bc742ef035048f/pkg/cmd/attestation/verification/sigstore.go)
exposes `verificationResult.signature.certificate`. Sigstore embeds the
[extensions](https://github.com/sigstore/sigstore-go/blob/v1.4.2/pkg/fulcio/certificate/extensions.go)
directly in the [certificate summary](https://github.com/sigstore/sigstore-go/blob/v1.4.2/pkg/fulcio/certificate/summarize.go).
[Fulcio's GitHub identity mapping](https://github.com/sigstore/fulcio/blob/e594bbfaf3a271bff3dbad17f5b877c7f5bf1bb0/pkg/identity/github/principal.go)
derives `runInvocationURI` from repository, run ID and attempt claims.
The verifier checks this certificate field, `sourceRepositoryIdentifier`
and `buildTrigger`. It ignores invocation IDs in workflow-supplied predicates.

The candidate workflow runs directly. Both `buildConfigURI` and
`buildSignerURI` must identify the reviewed candidate workflow at
`refs/heads/main`. Both `buildConfigDigest` and `buildSignerDigest` must
equal the approved commit. GitHub CLI's [signer workflow filter](https://github.com/cli/cli/blob/v2.106.0/pkg/cmd/attestation/verify/policy.go)
checks the signer identity. A reusable workflow can have a different
caller. The pair verifier rejects that configuration until separately
reviewed.

The GitHub CLI [direct dispatch](https://github.com/cli/cli/blob/960767c64680acbbe65c36e9c5bc742ef035048f/pkg/cmd/attestation/test/data/github_provenance_demo-0.0.12-py3-none-any-bundle.jsonl)
and [reusable workflow](https://github.com/cli/cli/blob/960767c64680acbbe65c36e9c5bc742ef035048f/pkg/cmd/attestation/test/data/reusable-workflow-attestation.sigstore.json)
fixtures illustrate both cases. An offline parser check decoded the public
certificate extension values and substituted each example's caller and
repository as the expected identity. The direct example passed and the
reusable one failed. This check tests the claim format. It cannot verify
a Renovo signature.

The [observed push](https://github.com/mkusaka/renovo/actions/runs/52740286382)
used runner images listing GitHub CLI
[2.106.0 on x86-64](https://github.com/actions/runner-images/blob/ubuntu24/20261129.29/images/ubuntu/Ubuntu2404-Readme.md)
and [2.107.0 on AArch64](https://github.com/actions/runner-images/blob/ubuntu24-arm64/20261213.212/images/ubuntu/Ubuntu2404-Arm64-Readme.md).
The corresponding [2.106.0 dependencies](https://github.com/cli/cli/blob/v2.106.0/go.mod)
and [2.107.0 dependencies](https://github.com/cli/cli/blob/v2.107.0/go.mod)
use Sigstore Go 1.4.0 and 1.4.1 respectively. Both expose all seven
certificate fields checked here. The push skipped signing and pair
verification. On a new runner confirm that `gh attestation verify --help`
supports `--format json` and the required policy flags.

Both architectures must have a verified certificate for the same manual
dispatch run and signing attempt. The standalone CLI inside GitHub Actions
requires the main candidate workflow and restricts the result to that run.
A rerun of verification can reuse a complete signing attempt at or before
the current attempt. If only one architecture was signed successfully in
each of two attempts, start a fresh dispatch for a complete pair. Missing
claims or an incomplete set of returned attestations can block verification.
Do not bypass the check with an individual archive result.

For repeated identical artifacts, the verifier intersects the returned
run and attempt pairs. Without an approval pin it selects the greatest
numeric pair as a deterministic tie-breaker. An approved activation
selects only the matching authenticated attempt, even if newer signatures
for identical bytes exist. Selection alone cannot establish freshness.
The workflow signs downloaded artifacts in separate jobs. The certified
attempt identifies the signing jobs. Determining the original build job
attempt still requires checking the artifact and build history for that run.

### Cross-architecture behavior

The preview matrix runs the extracted executable on each native runner.
Both builds must match the same reviewed input and output hashes from
[the behavior baseline](../fixtures/preview-behavior.json). The baseline
covers the mixed plan, the provider matrix, nine grouping cases and ten
offline SCM decisions. JSON object field order and whitespace are ignored.
Array order remains significant. The test also rejects unexpected warnings,
missing groups, empty dependency sets and any non-unchanged SCM decision.

Run `python3 -B scripts/check_behavior.py --binary unpack/renovo` to verify
a preview. When intentionally changing behavior, compare the affected JSON
reports to the reviewed predecessor and update just the affected hashes.
Do not regenerate them automatically during the build. A digest match only
establishes repeatability on those inputs. The separate upstream comparison
tests establish compatibility within their measured scope.

Each runner also executes the 4,096-job gate with the packaged binary.
These checks do not sign, promote or upload an archive on push.

### Clean target rebuild

Before running the candidate, each native runner builds from the locked
sources again in an empty target directory. Cargo's frozen mode disables
dependency resolution changes and network fetches. The executable bytes,
package archive and checksum file must match on the same host with the
same toolchain. The second copy stays on the runner. This exercise cannot
prove independent-builder reproducibility or supply release authorization.

## Pre-signing review

A manual candidate dispatch uses a read-only job to check the latest
push runs of CI and Reference checks for the exact main revision, then
reads main again. A newer failed or pending check prevents reuse of a
previous success. A revision with no matching reference run cannot be
signed through this path. Use a revision covered by both push workflows.
Both repository objects on each run must identify the reviewed project
by full name and numeric ID. The CI and Reference workflow IDs are pinned
alongside their paths in `scripts/release_checks.py`. A repository transfer,
replacement or workflow recreation requires independent review of those
bindings before another signing or promotion attempt.
The review job records both run IDs and checks the latest jobs for each
run. The test, SCM observation, comparison, fuzz, coverage and verification
jobs must each have a unique successful result. Missing or skipped required
jobs and partial page results block signing. The scheduled upstream
inventory job is excluded on push. The review records these six job IDs
before the separate signing jobs receive any write permissions. Every job
record must match the reviewed SHA, with distinct job IDs across both
workflows. The observation cannot lock the branch.
Recheck the revision before any promotion. This gate does not publish
a release, and ordinary pushes do not request attestations.

Both checks use the GitHub CLI to fetch the full REST records for the
highest matching run number per workflow. The
[workflow jobs endpoint](https://docs.github.com/en/rest/actions/workflow-jobs#list-jobs-for-a-workflow-run)
uses `filter=latest` and `per_page=100`. Each row must include a positive
integer `id`, the selected `run_id`, the exact `head_sha` and a nonempty
`name`. This includes skipped jobs such as `upstream`, whose success is
optional. For each required name the checker also expects exactly one
row with `status` set to `completed` and `conclusion` set to `success`.
For the six required jobs, the checker also matches the required step
labels in `REQUIRED_STEPS` in `scripts/release_checks.py`. Each required
step must occur once and complete successfully. Step numbers must be
positive integers unique within a job. Renaming a required workflow
step needs a matching review of that list. Unrelated housekeeping steps
can change. These checks detect missing or skipped execution in a green
job. A label alone cannot establish what code a workflow ran, so the
reviewed commit must include review of the workflow definitions.
Both run and job listings must fit their respective single pages.
Summaries that omit required fields cannot serve as receipts. The
checker requires a positive integer run attempt on the selected workflow
and on each job. A partial retry may reuse successful jobs from earlier
attempts. At least one required job per push workflow must belong to
the selected attempt. A page containing only older required results
cannot confirm a rerun, even if a skipped schedule-only job has a new
attempt number. A job from a newer attempt invalidates the observation. After
collecting the jobs the checker rereads both workflow lists, rejecting a
changed selection, attempt or conclusion before its final main ref check.
The API reads are separate and cannot prevent a retry after validation. The local activation
rehearsal simulates these responses, including a moved main ref. It does
not query GitHub.

## Activate and roll back a Linux executable

Use an existing private directory (mode 0700) on a durable local Linux
filesystem under trusted parents. Only one operator identity may write it.
Keep the signed archive pair, the source checkout and the reviewed archive
digest for **each** revision, including the previous one. The directory must
be outside the clean checkout. In the reviewed checkout, run the following
only when the rollout decision has been approved.

```sh
python3 -B scripts/activate.py "$ARCHIVES" "$REVISION" "$DIRECTORY" \
  --expected-binary "$CURRENT_BINARY_SHA256" --approved-archive "$ARCHIVE_SHA256"
```

For the first install set the expected binary to `empty`. Supply the exact
compressed archive digest for this CPU separately from the binary digest.
The command verifies the pair, rechecks the selected archive against the
approved digest, and installs only the executable under its content digest.
It serializes cooperating operators with a directory lock and replaces the
`current` symlink atomically. Start new processes using `$DIRECTORY/current`.
Existing processes keep their original executable. Restart them separately,
with configuration and runtime images approved for the same version.

For rollback, use the previous clean source checkout, both previous signed
archives, and the previous approved archive digest. Expect the currently
active binary digest. On interruption inspect `current` and the referenced
file digest before retrying. An interrupted staging attempt can leave
unused files. The tool never purges stored executables. The default switch
does not execute the candidate. Operational approval remains external.

### Require a sandbox check during activation

For a service that runs offline package jobs, use the explicit policy gate
on every activation, including rollback to a version supporting this check.
Keep an independently approved SHA-256 of the exact
[deployment preflight JSON](sandbox.md#deployment-preflight-for-a-private-worker-service)
for each revision. Include its trailing newline in the digest if present.
Do not compute the expected digest from unreviewed deployment input.

```sh
python3 -B scripts/activate.py "$ARCHIVES" "$REVISION" "$DIRECTORY" \
  --expected-binary "$CURRENT_BINARY_SHA256" --approved-archive "$ARCHIVE_SHA256" \
  --approved-sandbox-policy "$POLICY_SHA256" < "$PRIVATE_POLICY"
```

The flag authorizes execution of the selected, authenticated binary and
the preloaded manager images. Use a clean non-root account with the
reviewed service UID, stable trusted installation directory, delegated
cgroups and no available registry or publication credentials. Do not use
a privileged installer. The policy contains service and runtime settings
only. Stdin is limited to 64 KiB. Both archive attestations, the archive
digest and expected current binary must pass before execution.

Use a UTF-8 JSON object with exactly three fields. The installer rejects
duplicate keys, nonfinite numbers and floating-point overflow throughout
the input. The authenticated executable checks the full runtime policy
before launching any profile.

| Field | Required value |
| --- | --- |
| `schema` | Integer `1`. Booleans, floats and strings are rejected. |
| `service_uid` | Integer matching the service's nonzero real and effective UID. |
| `runtime` | Object with integer `schema` equal to `1`, positive integer `capacity_mib`, integer `workers` from 1 to 16 and a nonempty `managers` object. |

Each manager key must be `npm`, `cargo` or `bundler`. Its profile contains
`image` (the preloaded image ID with a `sha256:` prefix and 64 lowercase
hexadecimal digits), `memory_mib` (64–4096, within `capacity_mib`) and
`timeout_secs` (1–600). The probe covers only the listed profiles.

While holding the activation lock, the installer starts the staged binary
with `sandbox-check --policy` in the filesystem root, closes ambient
descriptors and forwards only a fixed system PATH and, when set, absolute
HOME and XDG_RUNTIME_DIR. Clearing environment variables does not isolate
files accessible to that account. Use an ephemeral authentication method
for attestation verification. The check runs under the same identity as
the installer. Only the exact success report for all selected profiles
and empty stderr allow switching. The installer bounds stdout to 256
bytes and rejects diagnostics without forwarding them. The 1,900-second
outer timeout covers up to three 600-second profiles and cleanup margin.
On timeout the installer signals the dedicated probe process group and
allows five seconds to reap its direct child. Detached runtime processes
and containers are outside that group. The normal Podman job timeout
remains necessary. Probe failure leaves the previous link in place.
Inspect interrupted launches through the runtime before retrying. A
staged executable may remain in the directory.

The installer rechecks the executable digest, permissions and current
link after the probe. Keep the same policy in effect when restarting
the service. This point-in-time test cannot enforce a later launch or
replace independent approval of a private batch.

The local switch rehearsal used two unsigned development builds in a
temporary directory and ran a mixed plan after installation, replacement
and rollback. All three succeeded. Authentication in integration tests
uses synthetic responses. Neither exercise demonstrates a live attestation.

A separate Linux rehearsal exercised the optional gate with two local
development binaries in a temporary directory. It used synthetic Git and
attestation responses and a Podman substitute visible only inside the
test mount namespace. The substitute checked the offline arguments and
returned fixed UID mappings and controller values. Initial installation,
upgrade, rollback and repeated activation succeeded. An observed 128 MiB
limit against a requested 96 MiB profile blocked the switch and preserved
the earlier target. This run checks the installer and CLI interface.
Physical worker isolation and kernel enforcement require the real OCI
tests.

The combined rehearsal adds two shadow rejection cases. A deliberately
incorrect corpus digest must stop the candidate before any planning.
An independently pinned 1 KiB RSS budget must reject the first actual
plan comparison. Both cases check that the previous executable and
`current` target are intact and that no pending link remains. The four
successful stages replay all nine read-only oracle pairs using the staged
native executable. Their 512 MiB and 10 second planner thresholds are
generous test bounds for debug builds.

A late refusal simulates main moving after shadow validation. Another
returns a successful reference job with its required public replay step
skipped. The release checker must preserve the previous binary in each
case. The upgrade retries the same candidate and approved corpus once
the synthetic responses report every required step. Initial activation
and upgrade validate the receipt, and rollback restores the prior build.

To replay all nine cases without real signing identities or deployments,
provide two distinct, locally reviewed Linux binaries of the native
architecture that support `plan` and `sandbox-check --policy`. An unstripped build
and a locally stripped copy exercise the same revision at distinct digests.

```sh
python3 -I -B scripts/rehearse_activation.py "$FIRST_BUILD" "$SECOND_BUILD"
```

Run as a non-root user on Linux x86_64 or aarch64 with Python 3.11 or
newer, bubblewrap, user namespaces, a merged system library layout and
executable temporary storage. Both binaries must fit the 64 MiB archive
entry limit. Only the native candidate executes. The other architecture
uses a synthetic ELF header. The test binds only the selected builds,
required source files, Python and system libraries read-only, and uses
private temporary storage for the staging directory and all simulated
state. It does not call Git, GitHub or a real Podman. The rehearsal requires
a private network namespace and fails if Bubblewrap cannot create one.
Use trusted builds only.
The test checks the number and order of simulated profile probes and the
active digest after each phase, without emitting file paths or digests.
After initial activation and upgrade, the rehearsal also passes the complete
activation record to the post-promotion auditor. It checks both archive
receipts, the independently repeated simulated main observation, reviewed
shadow and policy pins, and the installed binary under a shared lock.
Substituting the other build's receipts must fail without moving the
active link. Both receipt pairs are synthetic and remain in private
temporary storage. This does not verify real signatures or authorize a release.

### Bind activation to reviewed shadow plans

Use a trusted read-only directory holding complete snapshot and reference
pairs. Public inputs are acceptable when they represent the intended workload. Review the inputs and choose the limits independently of the candidate.
On the trusted operator machine compute the commitment with
`python3 -B scripts/rollout_shadow.py "$CORPUS" --max-rss-kib 65536 --max-median-ms 2000`.
The limits here are examples. Retain the approved digest outside the
deployment job. Do not take the digest from the candidate or the worker.

To enforce the comparison, pass all four options to `scripts/activate.py`
along with the reviewed archive, revision, directory and existing binary
fingerprint. The options are `--shadow-directory "$CORPUS" --max-rss-kib 65536 --max-median-ms 2000 --approved-shadow "$DIGEST"`.
These can be combined with the separate sandbox policy check. This mode
executes the authenticated candidate as the non-root service user before
changing the active pointer. Use a credential-free service and a trusted
private working directory. At most 1,024 ordered pairs are accepted, each
file at most 16 MiB. Both budgets and every pair of input bytes are bound.
Activation reads the corpus three times. It checks the approved digest,
verifies each pair immediately before replay, then recomputes the entire
digest after the last audit. A missing pair, changed digest, diagnostic,
non-repeatable output or budget overrun stops the switch. Reserve the
deployment lock for the full check, including three timed repetitions per
plan.

The two digest passes hash files in 64 KiB chunks. Replay loads a pair
at a time. At the maximum allowed size, each pass reads 32 GiB of corpus
data, for up to 96 GiB across the three passes.

Each shadow planner invocation has a 16 MiB stdout limit and a 60-second
deadline shared by output collection and exit. This applies to the
comparison, the initial measurement and each timed repetition. The reader
discards stderr and rejects oversized stdout before parsing JSON. Linux
`wait4` measures each planner's CPU and peak RSS. The RSS budget applies
to the maximum across all runs, including the comparison. The median uses
only the timed repetitions and includes draining the stdout pipe. The RSS and median time
budgets do not cap installer memory, storage latency or total rollout
time. Set resource limits and a deadline for the deployment job separately.

On Linux, use a directory path with no symbolic links in any component.
The activation reader opens each component relative to a pinned directory
descriptor. It pairs `NAME.snapshot.json` with `NAME.reference.json` in
sorted snapshot name order. Other names are ignored for pairing but
count toward the limit of 4,096 directory entries. Each member must
be a nonempty regular file. Nonblocking, no-follow opens prevent waiting
for a writer on a substituted FIFO or reading through a symlink. The
reader compares device, inode, length, ctime and mtime
at enumeration and before and after the bounded read.

The digest commits to the ordered contents and budgets. It does not
authenticate names, ownership or filesystem identities. Each pass opens
the directory afresh. A byte-identical replacement between passes may
therefore be accepted. The reader does not lock the filesystem, reject
hard links or prevent concurrent writes. Use an immutable snapshot
on trusted storage throughout the operation. Restrict access to sensitive
inputs and keep deployment approvals separate from the corpus.

The nine checked-in oracle pairs exercise this path with synthetic plans.
They cannot supply production evidence. The operator still needs actual
representative captures and separate measurements for registry access,
worker isolation and publication.

For public npm coverage, follow the [export and replay procedure](public-replay.md#rehearse-a-switch-using-the-public-npm-history).
The optional `--public-shadow` argument adds exactly 16 pairs to the nine
synthetic pairs in the rehearsal. A missing or extra file stops setup.
The export validates the reviewed public commitment. The rehearsal
computes its own combined test commitment with debug limits for 25 pairs.
It never signs an artifact or changes the deployed executable.

### Hosted worker switch trial

Main CI runs `scripts/rehearse_worker_switch.py` on the same disposable
runner that provisioned the rootless worker images. It verifies the
checkout revision and local preview archive again. It uses a stripped
copy of the same revision's debug build as a previous executable.
Both builds stay inside a new private temporary installation. No service
directory, attestation, deployment token or repository write is involved.

The deployment check in both worker switch and simulated activation
uses `sandbox-check --policy` with deployment and runtime schema 1.
These records contain no credential mode. The [private command rehearsal](security.md#rehearse-an-upgrade-and-rollback)
separately switches between private control versions on two selected
executables and checks single-use approvals.

The exercise calls the switch layer directly. Each successful switch
checks all three real worker profiles sequentially at 128 MiB per
profile and replays nine pinned plans. An attempted switch with a
64 MiB total budget must fail with the previous pointer intact. A second
valid-budget trial assigns the Node image to Cargo and requires the
manager capability check to refuse the switch without a shadow probe. The
trial then upgrades, repeats the upgrade and rolls back. This tests
the runtime and filesystem transaction on the hosted runner. The
separate release path authenticates archives and needs independent
production approval and a deployment-specific shadow commitment.

The hosted switch uses a separate 131,072 KiB and 2,000 ms shadow
commitment. Linux child peak RSS can include the launcher while it
retains both executables. The temporary debug copy has its symbol
tables stripped. The 65,536 KiB standalone gate remains in force.
A rehearsal pass cannot be substituted for that gate.

Each actual change of the current pointer now straddles an open planner
process. The rehearsal writes the first byte of the mixed fixture to the
old reader, withholds EOF, and changes the pointer. It checks the running
executable's identity through Linux procfs before and after the switch.
It then finishes the input and compares the result byte for byte with a
new process launched through the current pointer. Both plans must contain
one group and independent npm and Bundler jobs. The same check runs on
rollback. Two distinct local builds passed in both directions. This
covers concurrent readers of a disposable installation, without
simulating the lifetime of production workers or outstanding SCM writes.

After rollback the runner checks the two installed digests and starts
the [private command rehearsal](security.md#rehearse-an-upgrade-and-rollback)
under networkless rootless Podman. The real binaries switch between
scoped control schema 1 and scoped-by-default schema 2 with shared
single-use state. The nested registry transport and resolver adapters
are synthetic. The runner checks the complete aggregate response before
reporting `private_control_switch` with three selections and three replay
denials. Both binaries come from one checkout. Testing an actual previous
revision still requires two independently reviewed builds.

### Archive verification memory

The paired candidate checker authenticates the private copy of each
compressed archive before inspecting its members. It now checks the ELF
header and streams each member once, in chunks up to 64 KiB. The local
build verifier also compares every byte against the supplied build.
Local preview checks still accept the compressed archive in memory.
Paired verification copies each compressed input in chunks of at most
64 KiB into its own private temporary directory. The checker
compares the digest again after authentication and streams the verified
copy. Activation uses that same private copy before cleanup. Allow up
to 128 MiB of temporary disk space for the two archives. A Python test
measures traced allocations during the switch with one incompressible
and one highly compressible 8 MiB fixture. The 6 MiB threshold excludes
fixture setup, native allocations and the external attestation process.

Two local Linux process pairs with synthetic, highly compressible 16 MiB
ELF-shaped inputs for each architecture and a mocked attestation command
peaked at 102,188 and 102,408 KiB before the change. A chunked comparison
with tarfile's internal gzip handling still used 56,392 and 56,272 KiB.
Wrapping a gzip reader around the input before streaming the tar brought
both samples to 22,924 KiB. These are verifier measurements only. They
provide no evidence of an actual signature or release.

Activation keeps the two authenticated binary digests internal to the
checker. After matching the approved archive hash it copies the selected
executable into a private staging file with at most 64 KiB per read.
The byte count and digest must match before linking. A verified installed
copy can be reused. The signed-pair report still contains the reviewed
revision and a map of archive SHA-256 digests keyed by architecture.

For the same synthetic archive pair, two disposable Linux activations
with mocked Git and attestation responses peaked at 67,284 and 67,472 KiB
with whole-binary extraction versus 23,000 and 22,792 KiB with streaming.
The comparison includes paired verification and the local atomic switch.
Tests cover short reads, truncation, trailing data, equal-length changes
and preservation of the prior installation on failure.

### Process loss while linking a verified binary

On supported Linux filesystems the switch writes to an unnamed inode
with `O_TMPFILE`. It links the open descriptor under its digest after
checking and syncing the complete stream. A process exit before linking
releases the inode when the last descriptor closes. A process exit
immediately after linking leaves the verified file with a single name.
The retry checks the existing file and repeats all requested probes.
Permission, I/O and storage failures stop activation.

A disposable local trial with two Ohm builds and 16 approved public
shadow pairs exited 12 times after the file sync and once after linking.
The old selection survived every interruption. No staging names
remained and the subsequent switch and rollback both succeeded.

For compatibility on filesystems that reject unnamed files, the
switch retains named staging. An exit before linking can leave a
partial staging file that requires operator inspection. The switch
holds the directory lock while linking the staged file under
its digest and removing its temporary name. If the process exits between
those operations, a retry for the same authenticated digest can finish
the interrupted unlink. This is limited to one matching staging name,
exactly two links, the same inode, the expected size, owner, executable
mode and content digest. A different hard link, a staging symlink or
an unexpected link count blocks activation. Unrelated entries are never
removed. The normal checks still run before any pointer change.

An interruption just before replacement can leave a pending selector.
The name `pending-<binary-sha256>` is reserved for that target inside
the private installation. A later attempt to select the same binary
repeats the ordinary checks before reusing this entry. Only a singly
linked symlink owned by the service account with the exact target digest
is eligible. An unexpected entry blocks replacement and stays in place.
A different target has a different reserved name. Older random pending
names and unrelated files are left untouched.

The subprocess integration test exits immediately after the real hard
link and separately after the real pointer replacement. Before replacement
the previous binary remains current. After replacement a stale expected
digest must fail. Retrying against the observed digest and rolling back
must succeed. The tests simulate process exit, not a loss of durable
storage or a real attestation service.

If the directory sync fails after replacement, the new selection may
already be visible. Keep dispatch stopped and inspect the link and file
digest. Retry with that observed digest as the expected value, the same
approved candidate and all required checks. A retry with the selected
digest still syncs the locked directory and checks the resulting link
before acknowledging success. Persistent sync errors require storage
recovery. The same procedure applies to an interrupted rollback.

An activation without runtime probes also rechecks the previous selection
after staging. All tools that update the selection must still honor the
directory lock. These checks can detect some unexpected changes but cannot
serialize an independent writer that ignores the lock.

### Pin the reviewed pair before promotion

Use the successful manual dispatch's `verify-pair` job summary. Save just
its single JSON object as a private file outside the source checkout.
The operator must review that dispatch independently. Confirm the
`revision`, `signing_run.id` and `signing_run.attempt` against the signing
jobs. Compare the two `sha256` values with the `archive_sha256` values
from the corresponding native build receipts in that dispatch. Check
the rebuild results and artifact history too. A push receipt, an
individual checksum or a pair generated from local downloads alone
cannot authorize this decision.

On the review host, use the reviewed checkout and set `REVISION` and
`REVIEWED_SUMMARY` independently. This offline operation prints only a
digest. It does not run GitHub CLI or read the candidate archives.

```sh
python3 -B scripts/verify_candidates.py --review-digest "${REVISION:?}" < "${REVIEWED_SUMMARY:?}"
```

The input limit is 4 KiB. Formatting, key order and a copied trailing
newline do not affect the digest. The digest covers the exact bytes of
the verifier's sorted one-line JSON with a single LF, including both
architecture hashes and the signing identity. Missing fields, duplicate
keys, multiple records and a different revision fail. Transfer the
reviewed digest through the approval channel independently of the
archives. Do not use a digest generated from an activation receipt
to approve that same activation.

To automate the comparison against both build logs, copy the single
schema 1 JSON object printed by `verify_preview.py` in each native
`Verify packaged Linux executable` step. Save each as a private regular
file, without the log timestamp or other lines. Use the reviewed dispatch
and verify the job and attempt in Actions. The receipts contain no run ID.

```sh
python3 -B scripts/verify_candidates.py --review-digest \
  --build-receipts "${X86_RECEIPT:?}" "${ARM_RECEIPT:?}" \
  "${REVISION:?}" < "${REVIEWED_SUMMARY:?}"
```

This checks x86_64 followed by aarch64. Each receipt must fit in 4 KiB
and match the corresponding archive hash. Native executable hashes must
differ and both builds must report the same lockfile inventory hash.
Success prints the same pair digest. A disagreement suppresses the digest
and should halt review. This offline comparison cannot authenticate log
excerpts or establish that the rebuild and signing jobs succeeded.

### Recheck main immediately before promotion

For a new Linux deployment add
`--promote-main --approved-pair "${PAIR_DIGEST:?}"` to the activation
command with the existing `--approved-archive` native digest, approved
sandbox policy and full shadow options. Earlier main promotion commands
must add the pair digest. A missing, malformed or unmatched pair digest
blocks the switch before staging or runtime probes. Supply the policy on standard input. Use the independently
reviewed archive digest, current binary digest, policy digest and
shadow digest and budgets. The GitHub CLI needs read access to Actions
and refs in addition to the usual provenance verification.

After the candidate passes the sandbox and shadow checks, the installer
holds the exclusive local directory lock while it rechecks the exact
revision, both push workflows and all six required jobs, finishing with a
fresh main ref read. It verifies the installed file and current pointer
again before replacement. A missing check, an unexpected revision or a
query failure leaves the previous selection in place. A verified binary
may remain staged for retry. The JSON result includes the run and job
IDs under `checks`. With `--promote-main`, the `evidence` object also
records schema 1, host architecture, approved archive SHA-256, SHA-256 of
the policy bytes, reviewed shadow corpus digest and the two enforced
budgets. Record the complete successful response in the operator's
private deployment log. The response binds those inputs to `previous`,
`current` and the checked revision without copying credentials, policy
contents or corpus paths. It is an observation, not a signature.
Archive authentication is still mandatory. The check
cannot lock a remote ref and grants no authority by itself.

For a separately authorized rollback use the previous signed pair with
its own approval and configuration. Omit `--promote-main` when the
rollback revision no longer heads main. Rollback also accepts
`--approved-pair` when its reviewed summary is available. Retain the runtime and shadow
options to exercise the previous binary against the corresponding
reviewed policy and corpus.

### Manifest receipts in shadow runs

For each candidate group the shadow reader derives a sorted, unique
manifest list from job updates and requires an identical `checked_files`
receipt. It rejects duplicate manager and dependency pairs within a
manifest, control characters and Git metadata paths. A reference capture
continues to describe updates without requiring Renovo-specific fields.
This verifies the consistency of a plan. Execution and publication still
need independent review of the actual files.

### Signed pair input handling

The Linux verifier opens the artifact root one directory at a time and
rejects symbolic links in the input path. Each architecture must supply a
regular, nonempty archive and checksum file. The verifier opens files
without following links or waiting on a FIFO. It bounds the archive at
64 MiB and the manifest at 256 bytes and checks metadata before and after
reading. Both architectures are copied before the first attestation
request. Later changes to the source paths cannot select different bytes.
Authentication still checks the private copies against the exact approved
revision. Use trusted private scratch storage throughout verification.

### Main promotion evidence

A successful main promotion includes an `evidence` object with schema
version 1, native architecture, approved archive, policy and shadow
SHA-256 digests, and both budget limits. The `shadow` object records
the same corpus digest, case count, peak child RSS in KiB and the
slowest case's median elapsed milliseconds. The maxima may come from
different cases. These are planner subprocess measurements, so do not
use this peak to estimate total worker fleet memory. No private path,
package name or configuration value is included in the aggregate.
Keep the receipt alongside the independent signature verification.

The top-level `signed_pair` in a successful main promotion matches the
shape of the candidate workflow's `verify-pair` JSON. Compare its
`revision` and both entries in `sha256` against the reviewed summary.
The native entry must equal `evidence.archive_sha256` and the revision
must equal `checks.revision`. The installer records both authenticated
archive hashes from its private copies. It requires the pair approval
and the separate native archive approval before switching. Compare the signed pair's
`signing_run.id` and `signing_run.attempt` with the reviewed dispatch.
A push build alone
supplies neither a signed pair nor promotion evidence. Rollback without
`--promote-main` keeps the existing response and still verifies both
archives.

The `checks` receipt records workflow IDs and required job IDs in `runs`
and `jobs`. The parallel maps `run_attempts` and `job_attempts` identify
the results that were actually reviewed. On a partial retry, a job that
succeeded earlier can have a lower attempt number than the enclosing run.
A change in the selected attempt during collection invalidates the check.

### Exact preview layout

Verification accepts only the archive layout emitted by the reviewed
packager. It compares each fixed-size tar header before reading the
corresponding payload. The four files must appear in order with zeroed
member padding, two end blocks and zero fill up to the record boundary.
An extension header cannot request a larger metadata buffer. Reading
through the gzip trailer also catches truncation and extra decompressed
content. Repacking a valid build with another archive tool may fail this
check. Keep the original archive bytes for attestation and activation.

### Source consistency during signature checks

Both the pair verifier and activation CLI check the reviewed Git revision
and a clean checkout before invoking the attestation client and after
both archive inspections. Run from the root of a full, dedicated
checkout. The Git checks ignore inherited worktree and index overrides,
replacement objects and global Git configuration. They reject sparse
entries and files marked assume-unchanged. The verifier compares the
bytes of the regular files `Cargo.lock`, `README.md` and `LICENSE` against
their reviewed blobs, including when Git clean filters would conceal a
difference. It refuses symlinks for these inputs.

A persistent checkout change during the external
calls suppresses the report and blocks activation before deployment probes.
These observations do not lock a checkout or detect a change that was
reverted between reads. Use a dedicated immutable checkout for promotion.

### Required step coverage

The main push review checks 48 named steps across six jobs. The CI test
job must include the retry replay, dependency review, doctests, the
verified local preview replacement recovery, Python suite, shadow and scale gates, both planner inputs, fuzz compilation,
loopback authentication and the two networkless broker passes, including
the separate TLS broker image. The reference comparison must include
the live public metadata lookup, offline regeneration of frozen workspace
links and the final `Compare pinned Renovate and replay public snapshots`
step. The separate verification job must execute all named solver
checks, including the independent Verus budget and lifecycle specification
step. Each required step must occur once with a successful conclusion. Step numbers must place the required
checks in the reviewed order within each job, so a scale check cannot
precede the build it measures. The unit suite checks the labels
against the committed workflows and simulates each omission and skip.

The two native preview builds must also execute the independent local
preview recovery step and are direct dependencies of the manual review
job. That private-copy exercise never signs or changes the native
artifact selected for upload. The push check receipt covers CI and Reference checks only.
A historical step replay cannot authorize a different revision.

### Recheck the installation after main promotion

Keep the JSON output of a successful main promotion in private storage.
Run this optional read-only audit on the deployment host before main or
the reviewed job attempts change. Use the original approval inputs and
the independently retrieved x86-64 and ARM64 build receipts in that order.
The auditor needs GitHub read access to repeat the main check review.

```sh
python3 -B scripts/verify_promotion.py "$revision" "$install_directory" \
  --previous "$prior_binary" --pair "$approved_pair" \
  --receipts "$x86_receipt" "$arm_receipt" \
  --policy "$approved_policy" --corpus "$shadow_directory" \
  --shadow "$approved_shadow" < "$promotion_receipt"
```

Use `empty` for a fresh installation. The command checks the pair summary
and both native receipt hashes, common SBOM, shadow inventory and limits,
reported maxima, policy digest and exact reviewed checks. After the
GitHub queries, the auditor reads the shadow inventory and both build
receipts again. A change in the approved inputs, either binary digest
or the common SBOM digest invalidates the audit. This comparison cannot
detect temporary changes reversed between reads. Under a shared
nonblocking lock on the private install directory, it checks the selected
link and hashes the actual executable against the native build receipt.
It prints only a schema version, revision, architecture, executable digest
and case count. It never starts the installed program or changes a link.

A busy installation, an updated main ref or a new attempt can invalidate
this check even after a valid promotion. Investigate before acting. The
receipt itself is unsigned. This comparison depends on independent trust
in the original approvals and build logs. It cannot authenticate reported
timings, repeat the sandbox probe or prove what ran between observations.

### Check the candidate job history

On a review host with GitHub CLI read access, supply the independently
reviewed revision and Actions run ID. For an ordinary main push, run

```sh
python3 -B scripts/candidate_jobs.py "$REVISION" "$PUSH_RUN"
```

This checks both native jobs through the packaging step. The report
identifies the event and job attempts. It makes no claim about uploads
or signatures. For the separate manual dispatch, use

```sh
python3 -B scripts/candidate_jobs.py --dispatch "$REVISION" "$DISPATCH_RUN" < "$REVIEWED_SUMMARY"
```

The second command requires the reviewed pair JSON, both uploads,
the main review, both attestations from the stated attempt, subsequent
verification of each architecture and the final pair check. A later
verification rerun can reuse a complete signing attempt. The command
rechecks the run after reading job results. It rejects an attempt change
during that read. The step labels include pinned upload and attestation
actions. Review their labels when updating the workflow.

This read-only check does not fetch archives or authenticate a copied
summary. Independently verify the signatures, compare the native receipts,
check current main and obtain promotion approval as described above.

### Review a downloaded dispatch end to end

On a trusted review host, use a clean checkout of the candidate commit.
Obtain both native artifacts from the reviewed manual dispatch. Keep
the archives, native log receipts and reviewed pair JSON outside the
checkout. Set the revision, run ID and approved pair digest from the
independent review. The command needs read access to Actions and
attestations through GitHub CLI.

```sh
python3 -B scripts/review_dispatch.py "$CANDIDATES" "$REVISION" "$DISPATCH_RUN" \
  --approved-pair "$PAIR_DIGEST" \
  --build-receipts "$X86_RECEIPT" "$ARM_RECEIPT" < "$REVIEWED_SUMMARY"
```

This checks both archive signatures, their shared signing attempt, the
executable hashes in the two native receipts and the inventory generated
from the reviewed lockfile. It repeats the hosted job review and local
checkout and receipt checks before reporting success. Neither candidate
is executed. The output contains only the revision, run and attempt
identities and aggregate counts. The check cannot identify which build
log supplied an excerpt. Independently check that provenance and the
artifact history, especially after a rerun. No artifact is downloaded,
signed, installed or published by this command. A current main review,
shadow validation and deployment approval remain separate.


For the positive-only fixed contributor and packaged walkthrough, see
[ordinary offline distribution and contributor walkthrough](distribution-onboarding.md).
This is additive evidence and does not replace required target/build,
provenance, recovery or approval gates.
