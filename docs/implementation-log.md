# Implementation log

## Git and configuration

The local Git integration test created a branch in a temporary repository, repeated it without another commit, rejected a different base and changed manifest, and verified both the dirty working file and the staged blob survived. The snapshot reader also returned the committed bytes while the index differed. These tests used ohm-rust and mold. No remote PR was opened.

The planner now takes supplied preset snapshots, recognizes a subset of named presets, and matches regular expressions, globs, file and version selectors. Custom regex managers edit just the selected version capture. They share the plan and validation path with native managers. Full template compatibility and JSONata remain outstanding.

## Isolation and CI

The earlier workflow failed the Podman preflight with NotRootless. The old Go template could not distinguish missing fields from a failed isolation check. The preflight now requires a successful JSON response, a true rootless flag and cgroup v2. Verification requires a provisioned runner. No fallback to a native worker is allowed.

The curl loopback test first failed on a response without explicit framing. Adding Content-Length to the local TLS fixture made both the authenticated metadata read and redirect rejection pass. The real client still rejects redirects and requires verified TLS. The separate container artifact path remains offline. Neither test establishes transparent authenticated egress from a package manager.

## Local validation rules

Run the full locked workspace suite after changes. Record local results separately from the GitHub Actions run and distinguish ignored tests from passed tests. The release gate remains closed until the outstanding work in progress.md has evidence.

## Reproducibility and validation

Running compilation while another task edited provider fixtures produced tests linked against older provider code. The Kustomize and Bazel matrix failures disappeared on a fresh build of matching sources. Validation now uses a frozen source tree. Fifty manager cases and 42 registry pages passed together in a 105-test Nextest run. Separately, TLS loopback checked both public and authenticated requests. The scheduler tests detected six targeted mutations. Acknowledging these finite samples is important when reviewing future provider additions.

Two real upstream probes ran against the pinned Renovate revision. The SemVer probe agreed on six choices. The grouping probe matched two groups, four changes and zero warnings from five npm dependencies. The release data was synthetic. Repeating that grouping snapshot in shadow mode showed no differences. Keep reference capture separate from the planner being evaluated.

## Artifact batches and preview build

The local Git test rejected a lockfile with a different target before creating any branch. It then wrote the reviewed manifest and matching lockfile to a single new commit, leaving HEAD unchanged. A frozen build covering 70 manager identifiers and 60 registry page formats passed 121 ordinary tests and all-target Clippy. Five environment-dependent tests were separate. The TLS case passed locally. Two earlier CI builds failed that test at the transport boundary. A subsequent change made the curl redirect protocol set nonempty while keeping redirects disabled and exposing only the numerical process status on test failure.

The 60-manager optimized smoke build produced a preview archive. Checksum verification, binary comparison after extraction and the mixed plan passed. The CycloneDX inventory contained 84 registry packages. A scan for the known local home, project, build and toolchain prefixes found none in that executable. This does not provide a signature or attest to other builds.

## TLS and tool isolation on Linux

[CI run 52487970202](https://github.com/mkusaka/renovo/actions/runs/52487970202)
completed the authenticated and public loopback reads, redirect rejection,
rootless BusyBox probes, and separate npm, Cargo and Bundler artifact
generation. That revision passed every workflow step. It predates the
cancellation observer, integrated Git resolver and private socket tests.
The subsequent 90-manager snapshot passed 159 default local tests, with
eight environment-dependent cases handled separately, plus 26 Python checks.
The Unix channel tests used a new socket pair per request and a synthetic
child without inherited environment credentials.

## Checked publication and preset replay

[CI run 52489505072](https://github.com/mkusaka/renovo/actions/runs/52489505072)
passed the additional cancellation and timeout probes. They observe the
specific running container before signalling and confirm its absence after
the supervisor returns. The observed runtime supports the image ID format.
The later 111-manager and 78-datasource snapshot passed 175 default Nextest
cases, 27 Python tests and Clippy. Three offline shadow comparisons reported
zero differing entries and zero warnings. The preset case expands six
updates into three groups. The Git staging tests use real local objects
and a simulated remote. No live repository was used for publication tests.

The shadow benchmark now passes an empty environment to the planner and
uses a Linux pidfd to bound each sample to 60 seconds. The timeout test
checks that the terminated child is reaped. A deadline failure invalidates
the run. The release workflow checks the candidate signature in a separate
read-only job. The signing workflow still needs a manual rehearsal.

## Integrated lock checks

[CI run 52490275628](https://github.com/mkusaka/renovo/actions/runs/52490275628)
passed the integrated Cargo test. An offline container updated the fixture
against a local registry source. The validator checked the release digest
and Git objects, created the branch and recovered the same commit on retry.

For the native npm comparison, npm 11.21.3 generated separate v3 lockfiles
with `npm install --package-lock-only --ignore-scripts --no-audit --no-fund`
for picocolors 1.1.0 and 1.1.1 in an otherwise empty synthetic project.
The target URL and integrity came from the public registry's version
endpoint. Both lockfiles and only the normalized target record are retained
in [the fixture directory](../fixtures/npm). Local package preparation
could use the environment's network proxy. The credential-free direct
receipt command could not reach the registry from the same environment.
It remains a separate live check in the reference workflow.

The 123-manager snapshot passed Clippy and 196 default Nextest tests
at four test threads. The previous run reported one lingering stream
on a pure dashboard test. The repeat finished without a leak report.
The authenticated TLS probe passed separately. The native npm fixture
matched both original LF output and CRLF-translated output byte for byte.
Linux dashboard store tests exercised competing consumers and restart
recovery. Remote merge and review enforcement remain separate gates.

## Public planner and SCM recovery

[CI run 52494019401](https://github.com/mkusaka/renovo/actions/runs/52494019401)
passed the native npm fixture and the approval store checks. A subsequent
local GitLab simulation first failed because the fixture changed its
numeric project ID while its synthetic request router still expected the
old ID. Requiring the approved numeric ID and the namespace path together
now stops that request before any MR lookup. The resulting frozen build
passed 214 default Nextest cases, 32 Python tests, all-target Clippy, and
the four npm reference replays. The added replay exercises source URL
matching on React and Jest packages. None of these tests uses a live
installation or approval credential.

## Shared lock ownership, compatibility and memory

A single-manifest resolver cannot decide whether two sibling manifests
share a root lock. Keep its rejection path and require an explicit reviewed
member list for the separate workspace transaction. Replay a real npm
lock before and after the update and compare the Git tree, index and refs.
Verify compressed bytes against independent receipts before publishing.
Checksum validation alone cannot establish that a package is safe to run.

The [compatibility inventory](compatibility.md) distinguishes name matches,
local transformations, live reads and publication. Group comparisons use
five synthetic snapshots with a pinned upstream build. The ecosystem case
spans ten ecosystems and twenty dependencies. A release-history cache
reduces repeated sorting within one plan. Dropping unused PR text during
deserialization reduced measured peak memory on synthetic long-body pages.
See [paired measurements](benchmark.md) for workload sizes and timing
tradeoffs. Neither result establishes a production memory budget.

## Testing the packaged binary on its own project

A read-only check on Renovo's manifests found zero Cargo dependencies
because the parser only accepted three-component versions. The pinned
upstream extractor found thirteen registry requirements in the workspace
root and one in the fuzz project. The local path dependency is intentionally
excluded. This escaped the synthetic corpus because the earlier Cargo
fixtures used full versions. Keep both forms under test.

Run `python3 -B scripts/self_host.py --binary target/release/renovo` from
the checkout. The script independently joins both manifests to direct
Cargo.lock entries. It requires exact extraction, matching scope and
an empty update plan when presented with only the locked versions.
This offline check cannot establish whether newer releases exist.

## Extended differential and isolation exercises

The real npm archive rehearsal passed after downloading the reviewed
public leaf as opaque bytes. The mixed transaction test uses synthetic
payloads for npm, Cargo and Bundler. It checks all six committed files,
replay and the absence of a ref when evidence is missing or mismatched.
The opt-in archive path retains the receipt key including the manifest.
Reusing an approved checksum under another workspace is insufficient.

A subsequent Linux test build passed 322 default cases with 11 skipped.
A separate local lock validation fuzz campaign completed 8,192 executions
against twelve synthetic seeds, reporting 40 MiB RSS. This local campaign
did not use AddressSanitizer. The reference workflow runs the manifest,
registry and lock targets separately on nightly.

## Evidence from public projects

- Public Git snapshots exposed unsupported JSON5 policies and Ruby range
  syntax. Preserve rejection of unimplemented options. Use `inspect-config`
  for an aggregate preflight before running any worker. It returns no field
  names or user-provided values.
- Keep native planning and a versioned executable comparison separate.
  A matching mixed fixture cannot prove provider-wide equivalence. Verify
  actual edit bytes and repeat the plan after each historical change.
- An initial Go replay omitted pseudo-versions and correctly blocked
  publication. Seeding those versions from the reviewed files and using
  explicit loose action tags made the controls reproducible.
- Preserve default manifest behavior until lock-only scheduling is supported.
  Explicit npm auto removes three unnecessary proposals in one project.
  The pinned comparison separates manifest edits from upstream lock-only
  work. Unsupported peer widening is a refusal.
- A separate four-platform Homebrew transaction binds all nine edited spans
  to one proposal. Historical formula text alone supplies no verified
  distribution bytes.
- Use the latest [public replay](public-replay.md) and [compatibility
  matrix](compatibility.md) for measured counts. The release gate remains
  open for unsupported policies, live lifecycle recovery and signed artifacts.

## Approval boundaries for production use

The controller has three distinct decisions to make before a change can be
published. A repository rule can influence which updates form a group. It
cannot approve a registry read, approve a replacement document or approve
a remote write. The following evidence exercises those decisions separately.

| Boundary | Exercise | Residual limitation |
| --- | --- | --- |
| Metadata | Validate every job in the group before invoking the handle resolver. Recheck the deadline before and after resolution. | An operator still supplies authenticated grants and controls access to the secret store. |
| Worker | Enforce the 32 MiB batch allowance as output arrives, cancel unfinished peers and check tracked container removal. | The allowance bounds retained artifact bytes. Total process RSS also includes manifests, parsers and runtime buffers. |
| Manifest | Replay selected npm, Go, Docker and Actions changes against historical bytes and compare the complete file. | Historical target versions are supplied. An exact patch cannot authenticate registry provenance or reconstruct missing lock data. |
| Project state | Read repository identity, head and open pull requests twice. Verify an incomplete plan is held. | This exercises read-only recovery. Live draft publication and cleanup are separate operations. |
| Distribution | Check both native executable builds against the same 21 observations and rebuild from frozen dependencies. | An unsigned push cannot supply public signing or promotion evidence. |

### Choosing a measurement boundary

Generating the large npm input inside the benchmark driver contaminated
the child high-water measurement. The revised driver generates once,
starts a fresh measurement process and replays from a seekable file. See
[the measurements](progress.md#packaged-behavior-and-memory-trials).
Peak RSS improved in both local comparisons. The extra parser latency on
large inputs is why small snapshots retain the original slice parser.
The two preview runners enforce limits against the same output digest.

## Separate selection order from inventory order

Docker tags can compare equal despite spelling differences. Sorting tags
for an inventory destroys the order needed to reproduce the upstream
tie break. Keep the inventory sorted and preserve the source order on
the planning path. Exercise both paths against the same inputs.

## Verify lock targets at the worker boundary

A parseable lockfile may retain an old dependency. For private jobs even
a semantically compatible version may be outside the exact grant. Check
the edited manifest and selected lock entries before accepting output.
For independent literal npm pins, reuse the publisher's batch reconstruction
to avoid repeated parsing. Preserve ordered fallback for dependent edits.
The isolated worker result remains subject to publisher validation.

## Recheck the release run after reading job results

A partial GitHub retry retains the run ID. Earlier successful jobs may
remain valid while the failed job uses a later attempt. Read the selected
run attempts twice and reject changes across the observation window.
A change after the last read remains possible. Deployment still requires
the operator's independently reviewed archive and production inputs.

## Report independent comparison failures in a single run

The reference driver previously stopped at the first incompatible
projection. After shared fixtures are verified, independent projections
can all run even when one fails. Collect the failing script names and
exit nonzero at the end. Suppress raw comparison diagnostics to avoid
echoing local command arguments. Capture and checksum failures still stop
dependent comparisons. The driver tests simulate early and late failures
and fail if a mismatch is lost or a dependent replay starts prematurely.

## Keep the provider deadline fixture immutable

The coverage job at 4c476d0b reported an unexpected error before the
100 ms timeout in the Unix process test. The assertion did not retain
the OS code. A controlled Linux overlap with an inherited writable
descriptor produced ETXTBSY on 20 of 20 attempts before the sibling
exec, then 20 of 20 successful executions after it. A different-file
control succeeded in both phases. This is a reproducible mechanism,
not proof of the errno in that run.

Run the timeout case from an executable fixture in the checkout. Keep
the timer assertion and report the error class and raw OS code on
failure. The independent Python peer suite already serializes all nine
tests that install private executables, and the Git race integration
binary has one test. Neither needs a workspace-wide serialization rule.

## Compare grouping memory on identical work

The absolute worker limit alone cannot identify relative regressions or
detect divergent grouping. Keep the normalized
response equality check on each repetition and compare peak memory only
after it passes. Enforce the absolute ceiling and a relative ceiling of
25 percent of the paired upstream peak on both fixtures. A regression
test exceeds the relative ceiling by one KiB while the displayed
percentage still rounds to the threshold.

## Preserve long Docker tag components

Only the first three numbers interact with SemVer fields. Borrow the
remaining substring and compare significant decimal digits component by
component. Precision and suffix equality are prerequisites. This keeps
long sequences bounded by the registry tag length without allocating a
vector of numbers or silently rounding the tail. Reject numeric range
selectors on these tags because the three-field projection loses data.
The new cases include a 64-component tag exactly 128 bytes long.

## Verify preview contents before activation

The package format has four fixed regular files. Stream each canonical
header, bounded payload, record padding and final gzip trailer. Extended
tar names and sparse extensions are outside this format. The ABI reporter
and archive reader now check the same ELF machine and object type. These
structural checks cannot establish provenance or replace execution of
the signed candidate on both target architectures.
