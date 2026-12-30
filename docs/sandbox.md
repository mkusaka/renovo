# Offline sandbox

The supervisor supplies the complete local image ID and chooses the in-image executable. The launcher requires rootless Podman with cgroup v2. Both launch and inspection require one JSON object from Podman info. Repeated host, security, rootless or cgroupVersion keys, including escaped aliases, fail preflight. Unrelated fields are skipped. The administrator must provision delegated controllers and a clean service account without default mounts, hooks, environment injection or registry credentials. Never accept runtime settings, image IDs or credentials from repositories. Use trusted images free of embedded secrets.

Podman is invoked without image pulls, networking, HTTP proxy inheritance, image volumes or container logs. Both code paths request a read-only root, a 32 MiB private temporary directory, a nonroot UID, no capabilities, no new privileges, private namespaces, and CPU, memory, process and runtime limits. The host environment is cleared except for a fixed system command search path and the service account's home and runtime directories. There is no native fallback. The runtime timer covers the container. A separate wall-clock supervisor also covers the Podman preflight, startup, attached I/O and exit.

### Linux CLI descriptor boundary

Start the CLI with only the intended standard streams. Any additional
inheritable descriptors must be closed by the launcher or marked
close-on-exec. Clearing environment variables cannot close a socket.
The artifact, memory, statistics, tracked dispatch, locked resolution,
status and health commands check this before reading input, accessing
the launch ledger or invoking Podman. The policy and private commands
also have their own entry checks. The regression passes a synthetic
socket and a regular descriptor to each command with stdin held open.

These checks inspect descriptor flags in the single-threaded launcher.
Library users must manage inheritance across threads and all child
launches themselves. The worker separately checks its own descriptors.

## Status-only probe

`run_offline` disables standard streams and returns only success or a coarse error. Given a preloaded local image with a static BusyBox executable, set `RENOVO_TEST_IMAGE` to its complete local image ID with the sha256 prefix. Run:

```sh
cargo test --locked --test oci offline_jobs_are_unprivileged_and_disposable -- --ignored
```

Each of the two health jobs runs the artifact worker preflight before writing
a marker. It requires the same restricted identity, empty credential paths,
loopback-only interfaces and routes, private tmpfs, read-only root and
resource limits. A surviving helper, OOM event or denied task invalidates
the job before it can report controls. Each job requests enabled cgroups
and a private cgroup namespace.
The trusted BusyBox image checks for a cgroup2 mount and reports only three
kernel control records, capped at 128 bytes in total. The supervisor validates
them internally and never prints the readings. This uses the namespace inside
the probe without mounting or traversing any host cgroup path.

| Control | Required value for this probe |
| --- | --- |
| `memory.max` | Positive integer no greater than 134217728 bytes (128 MiB) |
| `pids.max` | Positive integer no greater than 64 tasks |
| `cpu.max` | Positive quota and period, with quota at most one period |

A stricter cap or another CPU period can pass. An absent, unreadable,
malformed or unlimited control fails the probe. Rootless operation and
cgroup v2 alone do not guarantee that all three controllers have been
delegated to a service account. Validate the actual account on each
deployment. A missing controller calls for runtime provisioning, with
no fallback to a host namespace or unbounded job.

See the [kernel cgroup v2 interface](https://docs.kernel.org/admin-guide/cgroup-v2.html)
and [Podman run options](https://docs.podman.io/en/latest/markdown/podman-run.1.html).
The check observes configured limits. It creates no artificial CPU, memory
or fork pressure, and does not establish throttling or OOM behavior under
load. It applies to the fixed health image. Other commands require their
own deployment evidence.

## Deployment preflight for a private worker service

On Linux run `renovo sandbox-check --policy` as the intended service
account before enabling its credential store. Supply an independently
reviewed numeric service UID and the same runtime object that will be
used for artifact dispatch. Keep this input under administrator control.
A repository must never select a probe image. For example, with a trusted
preloaded image ID and the expected UID in operator-provided variables:

```sh
renovo sandbox-check --policy <<EOF
{
  "schema": 1,
  "service_uid": $EXPECTED_SERVICE_UID,
  "runtime": {
    "schema": 1,
    "workers": 2,
    "capacity_mib": 768,
    "managers": {
      "npm": {"image": "$RENOVO_NPM_IMAGE", "memory_mib": 512, "timeout_secs": 90}
    }
  }
}
EOF
```

The command accepts at most 64 KiB on stdin. Before launching, it checks
the nonzero service UID, the same Linux descriptor policy used for private
artifacts, the schema, worker count, manager names, exact image ID syntax,
memory and timeout ranges, and that each manager fits into the budget.
It reads no Renovo credential files or manifests and consumes no approval.
Run with a clean Podman account, no runtime hooks or default mounts and
no registry login. Podman still needs its own local configuration.

The check starts one disposable container per configured manager,
sequentially, under the actual offline profile. It uses rootless Podman
with cgroup v2 and checks the same CPU, PID and memory controls as the
BusyBox probe. The shell checks a read-only root, writable private tmpfs,
loopback-only networking, UID and GID 65534, no effective capabilities
and no new privileges. It reports the kernel UID map to the supervisor,
which requires namespace root to map to the operator's service UID and
65534 to map to a distinct nonzero UID. This assumes the normal direct
rootless mapping. Nested namespaces and custom mappings need independent
verification.

Each manager image must provide a POSIX `/bin/sh`, `env -i` and an
executable on its configured PATH. The probe checks a clean shell launch
and looks up `npm` for npm, `bundle` for
Bundler and `cargo` for Cargo. It does not start the package manager.
In a fresh scratch directory it splits nine fixed bytes into a five-byte
manifest and a four-byte lock using `mkdir`, `wc -c`, `tail -c +6`,
`truncate -s` and `cat`. The Cargo probe also exercises `touch`.
The probe verifies both outputs without emitting them. A successful
lookup cannot establish the tool version, cache contents or ability to
resolve real dependencies.

Success returns only `{"schema":1,"offline":true,"profiles_checked":1}`
for this example. Missing tools, unreadable controls or other unsupported
profiles fail without printing paths, image IDs or UIDs. This diagnostic
trusts the preloaded tools and establishes a point-in-time configuration
check. It does not authenticate a later batch, test shared-host contention
or guarantee that a manager can finish inside its limits.

## Checks on each artifact job

Before reading the input frame or starting a resolver, the trusted shell
in each npm, Bundler and Cargo container checks its UID and GID, Linux
capabilities, no-new-privileges flag, seccomp mode, loopback-only network, read-only
root, writable scratch tmpfs and cgroup v2 mount. It requires a positive
memory limit within the job reservation, at most 64 tasks and at most one
CPU of quota. These checks also apply to measured and recorded jobs. They
use shell builtins and read kernel files with the input frame disconnected
from the checks. No extra container or credential is required.

Both the deployment check and the artifact guard require one record
per identity, supplementary group list, capability set, no-new-privileges
flag and seccomp mode in `/proc/self/status`. The supplementary list must
be empty or contain only the worker's primary group 65534. The
inheritable, permitted, effective, bounding and
ambient capability sets must all be empty. Seccomp must report filter
mode (`2`). This observes that a filter is active. Operators still need
to review the runtime's filter policy and image provenance.

Both the deployment check and the artifact guard require the scratch
mount to report `nosuid`, `nodev` and `noexec` as separate options, in any
order. Linux must report the requested 32 MiB as a single `size=32768k`
option. Missing, different or ambiguous sizes fail closed. Each artifact
guard also requires exactly one newline-terminated record in each of
`memory.max`, `pids.max` and `cpu.max`. These checks verify configured
limits without filling the mount or stressing a controller.

Podman receives the same memory and combined memory-plus-swap limits.
The deployment and artifact guards require a single zero in
`memory.swap.max`. If the kernel omits this control, they accept only
one `SwapTotal: 0 kB` record in `/proc/meminfo`. An active swap device
with no delegated control fails this check. On hosts without per-job
swap accounting the operator must keep swap disabled for the entire
run. The guard observes the kernel state only at entry.

After the resolver exits and before emitting any lock bytes, the bridge
reads `cgroup.procs` directly with shell builtins. The private cgroup must
report the bridge itself and no other visible process. A literal zero
for a task outside the private PID namespace is ignored and cannot serve
as evidence of the bridge. A surviving resolver helper could otherwise
modify the lock while the bridge streams it. Use a
dedicated cgroup with no additional init process or delegated subgroups.
This is a point-in-time observation. A trusted image and private process
namespace are still required. The ignored
`pinned_registry_then_offline_workers_detect_a_surviving_helper` test
runs the guard before, during and after a background helper on each of
the three pinned resolver images.

Every artifact job checks its fresh cgroup for failed allocations or forks.
`memory.events` must report zero for `oom`, `oom_kill` and, if present,
`oom_group_kill`. The `max` counter in `pids.events` must also be zero.
A missing required counter, duplicate, truncated record or failed event
rejects the output even when the resolver returned success. Ordinary
memory reclaim events can occur under pressure and do not by themselves
indicate a failed operation. Unknown event keys are ignored so kernel
extensions do not change the gate. The deployment probe runs the same
entry and resource checks before looking up tools, and the event checks
after the synthetic file split. These checks use shell builtins and emit
no cgroup data.

Before reading manifests, the guard rejects multiple mounts at `/`,
`/tmp` or `/sys/fs/cgroup` and any mount nested under `/tmp`. This keeps
the workspace, home and temporary Cargo directory on one scratch mount.
It also rejects mounts at common secret locations such as `/run/secrets`,
`.npmrc`, `.netrc`, `.cargo`, `.bundle`, `.docker`, container registry auth
files and Docker or Podman sockets. It inspects mount points without
reading their contents. A custom mount at an unrelated path or credentials
baked into an image still require review by the operator.

A fresh tmpfs can contain files copied from the image. Before consuming
the input frame, the worker checks the following names relative to its
verified home and working directory, `/tmp`. The deployment probe runs
the same checks before its scratch write.

- `.npmrc`, `.netrc`, `.git-credentials` and `.config/git/credentials`
- `.bundle/config`, `.gem/credentials` and `.local/share/gem/credentials`
- `.docker/config.json` and `.config/containers/auth.json`
- `credentials` and `credentials.toml` under `.cargo` or `cargo`

An entry at any of these names, even an empty configuration file or a
dangling symlink, fails preflight. The checks reject symlinked parent
directories before inspecting leaves and never open configuration files.
Keep offline caches separate from these names. Cache directories such as
`.npm/_cacache`, `.bundle/cache` and `cargo/registry` remain usable. The
Cargo recipe preserves the image's `CARGO_HOME`. For an absolute path
the guard checks each ancestor for links and both credential filenames
under the selected home. Relative paths resolve inside the new workspace.
Parent traversal is rejected for both forms. Other custom tool locations
still require image review. The preflight also requires the `workspace`
entry to be absent. The artifact bridge creates the directory exclusively
before consuming a frame.

Both checks require the three standard descriptors and reject any other
open descriptor before the first workspace operation. An inherited socket
can retain a connection outside an otherwise isolated network namespace.
The guard reads the two kernel interface headers followed by exactly one
loopback row. IPv4 routes and any available IPv6 routes must name only
loopback. These checks send no network requests. Keep Podman's separate
network namespace and host egress controls in place.

Both checks reject the following environment names, even when empty.
The shell tests presence without expanding or printing their values.

- Node and Yarn reject `NPM_TOKEN`, `NODE_AUTH_TOKEN`, `NPM_AUTH_TOKEN`,
  `YARN_NPM_AUTH_TOKEN`, `YARN_NPM_AUTH_IDENT` and both upper- and
  lowercase spellings of `NPM_CONFIG_USERCONFIG` and `NPM_CONFIG_GLOBALCONFIG`.
- Ruby rejects `BUNDLE_RUBYGEMS__ORG`, `BUNDLE_LOCALHOST`, `GEM_HOST_API_KEY`
  and `RUBYGEMS_API_KEY`.
- Other package credentials include `CARGO_REGISTRY_TOKEN`,
  `CARGO_REGISTRIES_CRATES_IO_TOKEN`, `NUGET_AUTH_TOKEN` and `COMPOSER_AUTH`.
- Registry and platform settings include `DOCKER_AUTH_CONFIG`, `DOCKER_CONFIG`,
  `REGISTRY_AUTH_FILE`, `GH_TOKEN`, `GITHUB_TOKEN`, `GH_ENTERPRISE_TOKEN`,
  `GITHUB_ENTERPRISE_TOKEN`, `GITLAB_TOKEN`, `RENOVATE_TOKEN` and
  `RENOVATE_HOST_RULES`.
- Proxy settings include upper- and lowercase forms of `HTTP_PROXY`,
  `HTTPS_PROXY` and `ALL_PROXY`.

The shell uses fixed names. It does not enumerate variable values or
match arbitrary per-host credentials. Review image contents and runtime
configuration independently and retain the clean resolver environment.

The ignored `pinned_registry_then_offline_workers_reject_foreign_credentials_at_entry`
test launches three disposable containers per resolver image. Its fixed
probe first checks that only standard descriptors remain open and that
the injected variable reached the shell. The regular guard must accept an
unrelated marker and reject a synthetic Docker credential in npm, an npm
credential in Bundler and a Bundler credential in Cargo. The third case
opens a synthetic extra descriptor, confirms it survives a shell launch
and requires the ordinary entry guard to reject it on each image. No registry
calls, real credentials or package manifests are involved. Only the test
launcher adds these variables. In each positive control container, the
test repeats the guard in a child with an empty `RENOVATE_HOST_RULES`.
That child must fail and a fresh process must pass. Creating an empty
`.netrc` in the private scratch directory must then block entry again.

The artifact recipes start each resolver through `env -i`. All three
receive `HOME=/tmp` and the trusted image's `PATH`. Bundler also receives
`GEM_HOME` and `GEM_PATH` when configured. Cargo may receive `CARGO_HOME`
and `RUSTUP_HOME`. npm receives no additional image variables. Registry
settings, proxy variables and Docker configuration do not pass through
this environment list. Keep secrets out of the image and its environment
even with this control. The trusted entry shell and bridge utilities
start before the resolver and share its container.

An unreadable or excessive limit fails the job without an artifact.
The supervisor can already have buffered input for that container. This
guard trusts the preloaded image and observes the startup state only.
Keep the separate deployment check for the host service UID mapping and
the scratch write test.

## Concurrent job isolation probe

With the same static BusyBox image, rootless Podman and GNU timeout, run

```sh
cargo test --locked --test oci concurrent_offline_jobs -- --ignored
```

The test re-executes a private test harness with synthetic npm, Bundler
and proxy environment markers. Both jobs use the production offline
launcher with distinct containers. A single Podman listing must show both
running with unique IDs on the selected image. The observer retries for
up to 30 seconds. Each job claims the same directory with an exclusive
mkdir and checks its owner file and the absence of the other manifest
for 20 seconds. The 55-second supervisor deadline includes cold startup.

Each job rejects the ambient markers and checks the kernel network
interface and route tables for any non-loopback interface. No packets
are sent to external destinations. The test uses synthetic manifest
filenames and BusyBox processes. The separate artifact tests exercise
the package managers themselves. Neither probe establishes that memory
and CPU controllers enforce their configured limits.

## Single-manifest artifact jobs

`generate_artifact` accepts a job, original manifest and optional previous lockfile. It reconstructs edits with the provider, passes content through stdin and collects a bounded UTF-8 lockfile from stdout. No repository directory or host cache is mounted. Manifest and lockfile sizes are limited to 8 MiB each. The supervisor writes a decimal `manifest_bytes:lock_bytes` header followed by LF and the exact UTF-8 payloads. Empty manifests and NUL bytes are rejected before launch. The fixed shell script drains the payload once into the private manifest file and checks the total byte count. For an existing lock it uses `tail -c +N` on that regular file and truncates the manifest to its declared length, then checks both sizes. The transient combined file and lock need at most 24 MiB of the 32 MiB scratch mount plus filesystem metadata. This avoids relying on separate pipe readers preserving subsequent bytes. This preserves CRLF, missing final newlines and literal delimiter text. Malformed counts, truncated payloads and trailing bytes stop resolution. Only the supervisor constructs frames. Byte counts do not authenticate their contents. Repository content never becomes shell source.

| Manager | Offline operation | Result |
| --- | --- | --- |
| npm | Install in lockfile-only mode with lifecycle scripts disabled | package-lock.json |
| bundler | Resolve using locally available gems | Gemfile.lock |
| cargo | Regenerate using a synthetic library target and offline index | Cargo.lock |

The trusted image must supply a shell, core utilities, the package manager and any required cached artifacts. A Job can update only one manifest in this runner. Workspaces, path dependencies and private downloads require further support. The returned artifact has manager-specific admission checks. It remains untrusted and must not be automatically published. No credential gateway is attached to these jobs.

For groups of independent stable exact npm pins, workers reuse the
publisher's single-pass manifest reconstruction. Each pin must match its
original declaration once. Other jobs keep ordered edits, with the first
edit reading the original input directly. Invalid paths or stale edits
fail before the resolver starts.

Private dispatch also requires each selected direct version to equal the
release admitted by the credential proxy. This applies to Cargo, npm and
Bundler even when editing the manifest preserves a range. A different
compatible release in an offline cache or prior lock fails the batch.
Unconnected offline runs retain ordinary range semantics.

For Cargo v3/v4 locks, the reader checks the package identity and
version against the input manifest. It requires each changed crate to
be a direct root edge with one matching crates.io entry, a well-formed
checksum and a compatible Cargo version. Aliases use the registry crate
name. Version-qualified edges can disambiguate two crate versions.
Workspace roots, mixed-source qualified edges and multiple requested
versions of the same crate are outside this worker profile. A checksum
with valid syntax still needs a trusted comparison before publication.

The npm v2/v3 reader rejects duplicate JSON keys. Each requested package
must occur in the expected root dependency section and have a direct
`node_modules` entry satisfying the edited requirement. An alias keeps
the local installation name and must identify the requested registry
package. Links and missing installations are refused even for optional
dependencies. npm may omit registry locators. A requested node's
`resolved` field, when present, must be a canonical HTTPS archive URL
without user information, query or fragment. This allows HTTPS mirrors
and excludes Git, local file and workspace substitutions. Unrelated
workspace links do not change the decision. The offline npm integration
test supplies a stale optional dependency, checks that its omission is
rejected, then retries with a matching installation. A second fixture
supplies a prior local tarball locator with an already matching install
version. The worker result must fail artifact admission. The direct check
does not establish integrity, source identity, v2 legacy map consistency
or transitive correctness.

For a nonempty Bundler update, the reader requires source sections with
at least one resolved spec, followed by populated `PLATFORMS` and
`DEPENDENCIES` sections. It accepts optional `CHECKSUMS`, `RUBY VERSION`
and `BUNDLED WITH` trailers in that order. Ordinary, tracked and measured
jobs also require exactly one direct entry and one resolved spec for each
updated gem. Its spec must appear in a `GEM` section even if the direct
entry omits a source marker. Unrelated gems may still come from `GIT`,
`PATH` or `PLUGIN SOURCE` sections. The direct requirement must reflect
the edited operator and version. Exact pins must resolve to the same
version. Numeric `>=` and `~>` ranges use a lower bound, and pessimistic
ranges also constrain the major (one or two components) or major and
minor (three components).
The admission check indexes only the requested names and borrows their
strings. Multiple platform-specific resolutions, nonnumeric range
resolutions and source-pinned direct entries for a requested gem fail
closed. A complete graph check, checksum and source approval are still
required for publication.

For an additional integration test, preload a trusted Node.js image with npm, sh, mkdir and cat. Set `RENOVO_NPM_IMAGE` to its full sha256-prefixed local ID. The fixture uses an existing locked dependency so no downloads are necessary.

```sh
cargo test --locked --test artifact npm_lockfile_uses_an_offline_private_workspace -- --ignored
```

## Supervisor memory during admission

After the attached process returns, ordinary, tracked and measured paths
release the combined worker input frame before decoding output. This
removes the lifetime overlap between up to two 8 MiB input payloads
(plus the length header) and parser allocations. The caller still owns
its original manifest and previous lock. Releasing a buffer does not
guarantee an immediate RSS decrease. Each result is decoded once per
job, with an index for its updates. npm drops its manifest index before
loading the lock. Its JSON reader retains selected direct entries and
the edited declarations. It also tracks object keys until each map
closes to reject duplicates, including escaped names. Broad maps
therefore still require memory proportional to their keys. The
supervisor checks the shared
cancellation signal before validation and again before handing back a
successful result. Cancellation does not interrupt the parser itself.

## Deadlines and cancellation

`run_offline_cancellable` and `generate_artifact_cancellable` accept a final shared `&Cancellation` parameter. Create a new `Cancellation::default()` for each job, clone it for the controlling thread, and call `cancel()` to signal termination. The original entry points use the same supervisor with a fresh unsignaled token. An expired or cancelled job cannot return an artifact.

On Unix, nonblocking local sockets let the supervisor check the deadline and cancellation during both reads and writes. The deadline begins before Podman preflight, after any in-process manifest preparation. Polling sleeps for at most 10 ms between checks. Every container receives a random supervisor-selected name. On failure the supervisor terminates and reaps any running client, then requests forced removal of only the named container with an independent five-second cleanup deadline. A cleanup failure returns `CleanupFailed` and requires operator attention. Container auto-removal and the runtime timeout remain enabled. Unsupported platforms return an error.

The deadline does not make process creation, OS-level kill or reaping interruptible. A supervisor crash still requires external orphan monitoring. Unit tests exercise blocked input and output, expiration, explicit cancellation and output limits against local Linux processes. Container cleanup must also be tested on a provisioned runtime.

## Batch supervisor

The supervisor requires unique keys in the `managers` and `files` maps.
It compares decoded JSON names, so an escaped character cannot hide a
second image policy or manifest at the same path. This also applies to
the manager map in a deployment profile. The reader inserts directly
into the destination map and rejects duplicates before reading their
values.

The `artifacts` command consumes a trusted schema 1 JSON object. Supply a planned `group`, original `files`, `capacity_mib`, a `workers` limit from 1 to 16, and a `managers` object mapping each manager to `image`, `memory_mib` and `timeout_secs`. Only the operator selects these settings. Split release metadata acquisition into separate one-shot lookups. Worker images and snapshot inputs must be credential-free.

Before dispatch, every selected policy must supply a local image ID with
the `sha256:` prefix and exactly 64 lowercase hexadecimal digits, 64–4096 MiB
of memory and a timeout of 1–600 seconds. If the last job has an invalid
policy, no worker starts and no reservation or launch record is created.
The launcher repeats the checks. This validates syntax and bounds only.
Image availability, provenance and host support remain deployment checks.

The dispatch library checks the same 16 MiB serialized batch limit as
the CLI before deserialization. For callers supplying typed inputs, the
coordinator also charges the original manifest and optional previous lock
once per selected job. No file may exceed 8 MiB and their combined input
must fit 16 MiB across all managers. Unselected files do not consume this
job input allowance. A late job exceeding either limit stops admission
before metadata authorization or launch. Edited manifests still undergo
their own worker-side size check. These limits cover input payloads and
do not measure allocator overhead or total process RSS.

FIFO reservations cover active worker memory limits. Each invocation sends just one manifest and optional old lock to each disposable container. A batch has at most 128 jobs. Results are ordered by path and capped at 32 MiB in total. Errors discard the group and signal active peers to cancel. The process still needs memory for the snapshot, pending work, I/O and Podman itself. Use an external service budget for those costs. The returned content is untrusted and must pass independent validation before publication.

### Streaming output budget

All workers in one tracked or untracked batch share a cumulative 32 MiB
artifact stdout allowance. Each worker atomically claims the entire read
before appending it to its output buffer. A read that exceeds the remaining
allowance fails without debiting a partial chunk. The 8 MiB per-file limit
also applies. Crossing either limit cancels the batch, including siblings
blocked on I/O. An exact fit remains valid. Permits return when workers
finish, but their artifact bytes stay charged through batch completion.
The dispatcher independently checks the total size of received artifacts.

Podman preflight, inspection and cleanup do not debit this allowance.
Callers constructing standalone jobs can share a fresh
`Cancellation::with_output_limit(bytes)` and inspect the remaining amount
with `remaining_output_bytes()`. The default signal has no aggregate cap.
These counters bound retained payload lengths. Each active output vector
rounds short reads up to a power of two, with growth limited to 512 KiB
of spare capacity and the stream limit. This permits up to 8 MiB of spare
capacity across sixteen active workers. The supervisor removes spare
capacity before returning each completed buffer. Allocation failure stops
the stream and cancels a charged batch. Control reads remain independent.
Allocator rounding, transient reallocations, per-worker 16 KiB read buffers,
parsing, I/O buffers and inputs still consume host memory.

#### Output capacity measurements

The deterministic `full_batch_compacts_every_output_without_returning_byte_credits`
test streams seven outputs of 4 MiB plus one byte each and one of 4 MiB
minus seven bytes, in 16 KiB reads. It sums capacities while dropping
each output in turn. A separate Linux microbenchmark kept all eight
buffers alive until process exit. It used the same 32 MiB byte pattern,
atomic length debits, a fixed 16 KiB source block and the reserve and
compaction functions built with optimization level 3. It omitted sockets,
Podman and parsing.

Each policy ran in 31 fresh processes after one warm-up. Runs were
interleaved in shuffled order on one CPU. Wall time includes process
startup. CPU and peak RSS are child measurements from `wait4`. Time and
RSS values are medians. Growth counts measure observable vector capacity
increases. The two bounded variants also requested eight final shrinks.
These are buffer allocation requests, not allocator-internal event counts.

| Policy | Growths | Retained capacity | Wall ms | CPU ms | Peak RSS KiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ordinary vector growth | 79 | 60 MiB | 63.52 | 44.38 | 33,960 |
| 25% growth with 1 MiB cap | 184 | 32 MiB | 69.11 | 45.00 | 33,956 |
| Aligned growth with 512 KiB cap | 111 | 32 MiB | 79.13 | 39.04 | 33,960 |

The aligned policy traded more growth operations than ordinary vectors
for a predictable capacity limit. Its measured median wall time increased
by about 25% in this sample. The host was under contention and 90th
percentile wall times exceeded 210 ms for all three policies. A second
run using 7,777-byte reads recorded 88, 208 and 119 growths respectively,
with wall medians of 66.11, 58.68 and 68.15 ms. These measurements show
no reliable throughput or RSS improvement. Unused capacity does not
necessarily occupy resident pages.

On a Linux host with rootless Podman, delegated cgroup v2 and the
preloaded npm image from the artifact probe, set `RENOVO_NPM_IMAGE` to
its local SHA-256 image ID. Run the boundary case directly with

```sh
cargo test --locked --test artifact npm_output_limit_cancels_the_batch_and_reaps_the_worker -- --ignored --exact
```

The probe runs the normal npm fixture with a one-byte aggregate allowance.
It requires a recorded launch after Podman preflight, rejection during
output collection, cancellation before a second launch and confirmed
container absence. A new signal then launches an inert shell with the
same image and ledger at the minimum 64 MiB setting. It checks the exact
`memory.max`, positive `memory.current` and absent prior workspace files.
Both ledger entries must become absent within bounded polling windows
while the original signal remains cancelled. This checks recovery from
output rejection without generating memory pressure or claiming that npm
can run within 64 MiB. The serialized artifact CI step includes this test.

With both resolver images provisioned, the ignored
`npm_output_limit_cancels_a_running_bundler_worker` test starts a real
offline Bundler job with a synthetic Gemfile that sleeps during resolution.
The supervisor waits for the container to be reported running before it
launches npm on the same one-byte allowance. npm must fail output admission
and cancel its sibling. The Bundler result must report cancellation, and
both launch records must become absent. This tests cancellation during
concurrent execution without depending on which resolver usually finishes
first or assuming that a launch record proves the container is running.

### Measuring dispatch reservations

Use `dispatch::generate_with_stats(runtime, group, files, &mut stats)`
with a reusable `DispatchStats::default()`. It returns the same result as
`generate` and resets counters on entry. The CLI and artifact format stay
unchanged. No metric contains a path, dependency name, image or input.
Invalid preflight leaves the counters zero. Once a batch enters dispatch,
counters remain available on failure even though all proposals are discarded.

| Fields | Meaning |
| --- | --- |
| `queued_jobs`, `queued_mib` | Initial queue size and sum of all worker memory limits |
| `pending_jobs`, `pending_mib` | Unstarted jobs and their combined limits at return |
| `peak_reserved_mib` | Largest simultaneous sum of charged permits |
| `peak_outstanding_jobs` | Largest number of spawned jobs whose results were still outstanding |
| `budget_stalls` | Admission attempts blocked by an unaffordable FIFO head with a free slot |
| `accepted_jobs` | Outputs passing path and size checks before the batch finished or failed |
| `reserved_at_exit_mib` | Outstanding weight after joining workers, expected to be zero |

The supervisor receives the permit alongside each worker result. This keeps
the reservation charged until the supervisor handles that result. Sampling
after each admission captures the peak even for immediately completed
workers. A failed batch joins active workers and releases their permits.
These are reservation counters. Measure host RSS and cgroup usage separately.

For example, the weighted test queues Bundler at 128 MiB, Cargo at 192 MiB
and npm at 64 MiB. With 192 MiB available, FIFO holds npm behind Cargo.
The initial total is 384 MiB and the peak is 192 MiB. With a 320 MiB budget
and two workers, cancelling the first pair leaves npm's 64 MiB unstarted.
Run `cargo nextest run --lib dispatch::tests` to check the examples.

### Shared supervisor budget

A long-running Rust service can share one `dispatch::SupervisorBudget`
by reference or through `Arc`. Use its `generate_with_stats` or
Linux `tracked_artifacts` method for **every** batch sharing the limit.

```rust
use renovo::dispatch::SupervisorBudget;
use std::{num::NonZeroU64, sync::Arc};

let service = Arc::new(SupervisorBudget::new(NonZeroU64::new(384).unwrap()));
// Share the same service with each caller and keep one ledger per group.
let files = service.tracked_artifacts(&input, &ledger)?;
```

Each call reserves the full configured `capacity_mib` atomically before
authorization or worker startup. This conservative charge can exceed
what a small batch actually uses. Two 192 MiB groups fit a 384 MiB pool.
A third group receives `supervisor capacity unavailable` immediately.
The service decides when to retry. Never fall back to an unbudgeted run.
An admission refusal creates no launch record and leaves the supplied
counters at zero. The reservation is returned after all scoped workers
join, including failure and cancellation. `available_mib()` is only a
snapshot. Do not use it as an admission check.

On Linux, pass the same budget to
`isolation::scoped::local::private_artifacts_report_with_budget` for a
private dispatch. It requires the usual private process and
control stream. It reads the single top-level positive `capacity_mib`
from the bounded batch object before opening the policy or credential
directory. A missing, duplicate, overflowing or unaffordable reservation
leaves the replay pin untouched. Once funded, the ordinary policy load
still consumes the pin before full batch validation. The reservation
lasts through worker cleanup and private output persistence. Only the
existing aggregate report is returned. A failed report with zero counts
cannot establish whether a pin remains available. Inspect private replay
state before retrying.

These reservations apply only to callers sharing the same budget. Free
unbudgeted functions, an already loaded `Source`, CLI invocations and
other processes do not share it. Enforce process and host budgets
separately for input snapshots, planning, supervisor RSS, runtime overhead
and orphan recovery. Individual cgroup peaks cannot establish a simultaneous
host peak.

### Comparing the same fixture under a tighter budget

On the provisioned Linux runner with the three preloaded tool images,
Rake version and readable cgroup v2 `memory.peak`, enable two additional
budget profiles while running the mixed fixture.

```sh
RENOVO_TIGHT_BUDGET=1 cargo test --locked --test artifact real_mixed_batch_stays_within_two_worker_reservations -- --ignored --exact --test-threads=1 --show-output
```

| Expected reservations | Ordinary | Tight | Serial |
| --- | ---: | ---: | ---: |
| Worker limit | 512 MiB | 128 MiB | 128 MiB |
| Queue total | 1536 MiB | 384 MiB | 384 MiB |
| Batch capacity and peak reserved | 1024 MiB | 256 MiB | 128 MiB |
| Peak outstanding / FIFO stalls | 2 / 1 | 2 / 1 | 1 / 2 |
| Outstanding at exit | 0 MiB | 0 MiB | 0 MiB |

Both additional runs must reproduce all three lockfiles byte for byte. A separate
instrumented pass under each configuration prints sanitized numeric reports.
The tight and serial passes each require three positive peak readings
and three exact 128 MiB limits. Missing counters fail this opt-in. Compare reports by
`stats.peak_reserved_mib`. The test deliberately leaves three slots available
in all three runs. It verifies admission under memory pressure from reservations
without inducing an out-of-memory event. These synthetic projects establish
neither real-world memory savings nor a recommended default.

#### Hosted observations at `78c5bdc`

[CI job 162751902348](https://github.com/mkusaka/renovo/actions/runs/52596725755/job/162751902348)
ran the mixed npm, Cargo and Bundler fixture in separate rootless
containers. All three profiles accepted three jobs, reproduced the
same lockfiles and released every reservation. Separate instrumented
runs recorded the largest individual worker cgroup peak in each profile.

| Profile | Largest worker peak (bytes) | MiB |
| --- | ---: | ---: |
| Ordinary | 36,995,072 | 35.28 |
| Tight | 36,806,656 | 35.10 |
| Serial | 37,302,272 | 35.57 |

These measurements include charged cache pages and exclude supervisor
memory. They do not identify a specific manager or measure simultaneous
service usage. This run predates the deployment tool lookup and split
diagnostic. It exercised the actual resolver commands on synthetic inputs.

#### Hosted observations at `4c476d0b`

[CI job 163112542459](https://github.com/mkusaka/renovo/actions/runs/52704792704/job/163112542459)
ran nine provisioned artifact tests and four private registry plus
worker tests. This included cancelling a live Bundler job when npm exhausted
its output budget and refusing a cached compatible npm version outside its
private approval. It predates the 1,024-edit npm probe and control schema 2.

| Profile | Reserved peak (MiB) | Three worker peaks in ascending order (bytes) | Reserved at exit (MiB) |
| --- | ---: | --- | ---: |
| Ordinary | 1,024 | 10,723,328 / 21,626,880 / 36,646,912 | 0 |
| Tight | 256 | 10,723,328 / 21,479,424 / 37,462,016 | 0 |
| Serial | 128 | 10,846,208 / 21,639,168 / 36,941,824 | 0 |

Each profile accepted all three jobs. The smaller reservation changed
concurrency and left the lockfiles unchanged. These counters cannot
measure the supervisor memory saved by dropping accepted payloads.

### Measuring worker memory

On a rootless cgroup v2 host, supply the regular artifact request on
private stdin to `renovo artifact-memory`. The command performs a separate
batch with the normal package manager recipes. The supervisor discards
each accepted payload after checking its path and byte budget. It retains
the path for duplicate detection and keeps the bytes charged to the
cumulative limit. Completed workers waiting in the result channel can
still hold payloads. The ordinary `artifacts` and `artifact-stats` commands
do not require peak measurement support.

The ignored `grouped_npm_worker_measures_a_thousand_direct_edits` probe
requires `memory.peak` and the preloaded npm image. It sends 1,024 exact
direct edits in reverse source order through one 256 MiB worker. Every
target installation is already available in the prior lock. The worker
must update the declarations, retain the corresponding nodes and charge
the precise lock and measurement trailer bytes. The log includes only
the manager, counts and memory sample. This measures a single synthetic
offline resolution, without fetching archives or estimating whole-service
RSS.

[CI job 163116116145](https://github.com/mkusaka/renovo/actions/runs/52705893608/job/163116116145)
at `26fe43d5` returned a 96,465-byte npm lock for all 1,024 edits. The
worker reported a 45,064,192-byte cgroup peak under a 268,435,456-byte
limit. This is one hosted sample and does not include the supervisor or
network transfers.

The opt-in recipe checks for a unified controller mount and reads
`memory.max` and `memory.peak` from the private cgroup namespace after
the tool exits and its lockfile has been streamed. The shell appends a
framed trailer to that stream. The trailer also counts against the 8 MiB
per-worker and 32 MiB batch output budgets. The supervisor removes it
before validating the lockfile. It rejects missing, malformed, unlimited
or zero values and a maximum above the requested limit. A failed batch
emits no partial report. There is no fallback to reservation weights.

The schema 1 JSON report includes `stats` (reservation counters),
`workers` (one pair of `maximum_bytes` and `peak_bytes` per worker, sorted
by peak then limit), and `largest_worker_peak_bytes`. There are no paths,
image names or dependency names. An individual peak may exceed its limit
transiently. Preserve such a reading for investigation. The cgroup peak
includes charged memory such as file cache. It excludes the supervisor
and other workers. Peaks may occur at different times. Adding them does
not give a simultaneous batch high-water mark. Use a dedicated host
measurement to determine whole-service memory use.

These are worker-reported diagnostics through the read point. A compromised
worker can misreport them. Never use them to authorize a job, raise a
budget or decide whether enforcement is working. The launch limits and
resource checks still apply independently.

After provisioning all three offline test images, run the following to
collect numerical evidence. The test requires one positive reading from
each worker. On a host missing `memory.peak` it checks for a failed CLI
and verifies the counter's absence in a separate isolated container.
Local parser and shell tests use synthetic controls and do not establish
any production memory figure.

```sh
cargo test --locked --test artifact real_mixed_batch_stays_within_two_worker_reservations -- --ignored --exact --show-output
```

## Offline Cargo and Bundler image probes

The additional tests use the official Rust 1.95.0 and Ruby 3.4.8 slim
Bookworm images, pinned by index digest. Run the following in a trusted CI
step after provisioning the npm image. The Rust context contains only a
synthetic package and a local directory source. Its fake digest is a marker
for the test and must never be accepted as registry provenance. The Ruby
fixture pins the version of Rake already bundled with the selected image.

```sh
context=$(mktemp -d)
cat > "$context/Containerfile" <<'EOF'
FROM docker.io/library/rust@sha256:d7482085ff5b415f84dba5647ae71606650bdef00db7aeb69f4b3d170c3e4082
ENV CARGO_HOME=/tmp/cargo
RUN mkdir -p /.cargo /fixture/demo/src && \
    printf '[source.crates-io]\nreplace-with = "fixture"\n[source.fixture]\ndirectory = "/fixture"\n' > /.cargo/config.toml && \
    printf '[package]\nname = "demo"\nversion = "1.1.0"\nedition = "2021"\n' > /fixture/demo/Cargo.toml && \
    touch /fixture/demo/src/lib.rs && \
    printf '{"files":{},"package":"%064d"}\n' 1 > /fixture/demo/.cargo-checksum.json
EOF
podman build --network=none --tag localhost/renovo-cargo "$context"
id=$(podman image inspect localhost/renovo-cargo --format '{{.Id}}')
export RENOVO_CARGO_IMAGE="sha256:${id#sha256:}"
id=$(podman pull --quiet docker.io/library/ruby@sha256:1af92319c7301866eddd99a7d43750d64afa1f2b96d9a4cb45167d759e865a85)
export RENOVO_BUNDLER_IMAGE="sha256:${id#sha256:}"
RENOVO_RAKE_VERSION=$(podman run --rm --pull=never --network=none --read-only --user=65534:65534 --cap-drop=all --entrypoint=ruby "$RENOVO_BUNDLER_IMAGE" -rrake -e 'print Rake::VERSION')
export RENOVO_RAKE_VERSION
cargo test --locked --test artifact -- --ignored --test-threads=1
```

Run a single provisioned test with the filter `cargo_lockfile_uses_local_source`
or `bundler_lockfile_uses_installed_gem`. Both generate a new lock with no
prior file. The checks cover the edited dependency version in the generated
artifact. They do not establish registry provenance or publication eligibility.

The Bundler test first starts Ruby via `/usr/bin/env` in a separate
control container. It requires at least one harmless variable from the
image or runtime (`RUBY_VERSION`, `container` or `HOSTNAME`). A synthetic
Gemfile then checks that none of these names reach the resolver and that
`HOME` is `/tmp`. The test checks presence without printing values. A
custom test image with no control marker fails this check.

The Linux test `malformed_lock_after_resolver_success_is_reaped_before_retry`
uses a synthetic Gemfile whose Ruby exit hook replaces the disposable
lock in two successive jobs. The first emits both headers with no
resolved specs or dependencies. The second returns a structurally valid
lock pinned to the old Rake version. The supervisor must charge the
exact returned bytes, reject each artifact and observe each recorded
container as absent. A fresh job using the same image must find no prior
scratch marker, generate a valid Rake lock and leave all three ledger
entries absent.
This covers output rejection after a successful process exit.

For a concurrent pair using just the preloaded npm and Bundler images, run

```sh
cargo test --locked --test artifact scoped_npm_and_bundler_workers_overlap_then_disappear -- --ignored --exact --test-threads=1
```

The first job waits up to 15 seconds for both preflight records before
launch. Both workers verify a read-only root filesystem, non-root UID and
GID, a writable tmpfs and loopback-only networking. They create the same
exclusive directory on separate tmpfs mounts. Each runs its package manager
offline on a fixed synthetic manifest, verifies the resulting lock and
checks for the other worker's files once per second for six seconds.
Each also writes a harmless comment in its home configuration file
(`.npmrc` or `.bundle/config`). Before resolution and at each sample,
the worker verifies its own comment, absence of the sibling file and
broker directory, and finite cgroup v2 ceilings. The npm job requests
512 MiB and Bundler 384 MiB, with 64 tasks and one CPU each. Both jobs
require positive current memory and task counts. These samples establish
active accounting. A simultaneous peak requires separate host measurements.
A tighter ceiling is accepted. A local shell test injects changed files and limits into
temporary directories without running either package manager.
The supervisor requires two distinct running container IDs in one ledger
observation and confirms both entries are absent after exit.

On Linux the host test acts as the broker. It resolves a synthetic marker
through `PrivateFiles` from a private directory before launch and during
overlap. Workers receive the random directory basename only and must find
neither the directory nor a readable marker under their own temporary root.
GNU timeout bounds two Podman inspections of the same tracked pair. The test
projects only init PIDs and user mount types, allows only tmpfs entries and
checks the host owner of each init process directory between observations.
Both owners must differ from root and the broker. Workers may share a
subordinate UID. The runner must expose those directory attributes and
the three processes' cgroup v2 memberships through host procfs. The test
requires distinct worker subtrees with neither worker nor the broker
beneath the other worker's controllers. A common delegated parent is fine.
Compare paths in the host namespace because each private namespace can
show its own root as `/`. The test never reports the paths or process IDs.

This status-only probe embeds the synthetic inputs in trusted shell
commands. The separate artifact tests exercise the stdin bridge. No
repository data or registry credentials belong in these commands.

## Runtime cleanup probe and limits

On a dedicated Linux CI account with GNU timeout, rootless Podman and the
preloaded BusyBox probe image, run the ignored tests together.

```sh
cargo test --locked --test oci -- --ignored
```

The cleanup test waits until Podman reports a running process for the exact
image and test marker. One job receives a cancellation request through the
supervisor's shared token. A second reaches its deadline. The test checks
that both exit unsuccessfully and that Podman reports each full container
ID absent, including stopped containers. It never removes containers itself.
The timeout case accepts a runtime failure near the deadline because Podman's
own timer and the supervisor can race. Individual observation commands have
a separate timeout.

After these checks the same test starts a batch with two separate
`run_offline_cancellable` calls. Each gets a clone of the same cancellation
handle, as in the dispatch supervisor. The controller waits for Podman
to report two distinct running IDs in one snapshot before signalling once.
Both calls must return `Cancelled` and both IDs must disappear. A missed
observation triggers cancellation for cleanup and fails the test.
Run the ignored tests on the target runtime to obtain this evidence.
The ordinary tests only exercise the ID matching logic.

This test covers cooperative cancellation and deadline cleanup on a functioning
host. It does not cover host signals, supervisor crashes, loss of the runtime,
orphaned helper processes, uninterruptible kernel waits, or cleanup of external
storage. Rootless containers share the host kernel. These probes do not
establish VM-equivalent isolation, prove all outbound networking impossible,
or measure enforcement of memory and CPU limits. Production operation still
requires dedicated runtime accounts, image review, resource monitoring and
independent reconciliation of interrupted jobs.

## Deployment health check

Run `renovo sandbox-check IMAGE_ID` as the same unprivileged service
account that will run offline jobs. Supply the operator-approved local
SHA-256 image ID of the static BusyBox probe built by CI. The command
accepts no program, environment overrides, volume or network arguments.
It starts two successive jobs, each limited to 128 MiB and 30 seconds.
Each verifies UID and GID, the working directory, the loopback-only
interface list, read-only root mount, writable temporary filesystem and
configured cgroup v2 memory, PID and CPU ceilings.
It creates a marker that must not exist in the next job. Standard output
contains only a versioned success report. A failed probe means the
supervisor should not admit work on the node. The probe tests this
specific deployment and image, without authenticating other images.

## Observe an isolated batch

`renovo artifact-stats` accepts exactly the private `artifacts` envelope.
It runs the actual offline resolvers and returns only schema 1, success
and aggregate dispatch counters. Both this command and `artifact-memory`
drop each accepted payload on the coordinator immediately after checking
its path and byte allowance. Library callers can choose `dispatch::artifact_stats`
for this behavior or `dispatch::artifacts_measured` to retain the proposed
files. The command exits
unsuccessfully for a rejected batch. A request that never reached dispatch
can result in no report. An invalid dispatch request produces zero counters.

The mixed runtime test supplies three distinct images and requests three
512 MiB workers with a 1,024 MiB batch ceiling. It checks that at most two
reservations coexist, all three lockfiles match the intended dependencies
and the final reserved amount is zero. These are scheduler counters. The
aggregate is not a measurement of physical RSS or host overhead.

## Read-only inspection after supervisor interruption

The Unix library offers `sandbox::inspection::run_tracked_offline` for
operators that keep a private durable launch log. Its callback receives
the supervisor-generated random name, the full local image ID and an empty
container ID before Podman starts the job. Persist this identity alongside
the intended job and runtime account, then return success. A recording
error prevents launch. The callback must have its own bounded I/O because
the supervisor cannot interrupt a synchronous callback. The original
launch deadline still applies when it returns.

For the same trusted runtime account, pass 1–128 log entries to
`sandbox::inspection::inspect_registered`. No repository or worker input
may supply this list. The function checks rootless cgroup v2 and issues
one [Podman listing](https://docs.podman.io/en/v4.9.3/markdown/podman-ps.1.html)
with an anchored filter per generated name. Both commands share one
ten-second deadline. Only container ID, image ID, name and state are
requested. Output is capped at 256 bytes per requested entry in aggregate.

Results follow the input order. A matching name and image permit recording
the observed full ID if the previous supervisor stopped before saving it.
Once known, always supply that ID on subsequent inspections. An unexpected
name, mismatched image or ID, duplicate identity, invalid row or failed
command rejects the entire observation. A successful empty listing means
no recorded names were visible in this snapshot. A renamed container, a
different runtime account, or a concurrent launch can change that result.

The inspection code never stops, removes or restarts containers. Presence
does not establish abandonment. Reconcile observations with the external
job log and supervisor liveness before deciding on recovery. The inspection API
does not authenticate an operator or scan for unrecorded containers.
Existing artifact and untracked launches do not automatically enroll. The ordinary tests use synthetic Podman rows. They exercise
identity matching and cancellation without a live recovery operation.

### Private Linux launch records

A supervisor can open one `sandbox::inspection::Ledger` per batch. Provision
a dedicated directory owned by the service account with mode 0700, below
trusted parent directories and outside repositories, shared caches and
worker mounts. Use a local filesystem supporting advisory directory locks
and file and directory synchronization. Linux procfs must be available.
Open the ledger once and share its reference across the batch. The
exclusive advisory lock lasts for the lifetime of that handle.

The tracked dispatcher calls `Ledger::reserve_dispatch` before metadata
authorization. This reserves the empty ledger until the coordinator
joins all workers. A second group sharing the handle, a recursive call
from authorization or a manual `Ledger::record` during dispatch fails
immediately. Workers in that dispatch use `Batch::record`. Read-only
inspection stays available. A denied authorization that wrote no launch
record leaves the ledger available for a later dispatch. Once a launch
is recorded, keep that directory for recovery and provision a fresh
directory for the next group.

Without the [shared supervisor budget](#shared-supervisor-budget),
two simultaneous groups on separate ledgers with 256 MiB each can
reserve 512 MiB of worker limits together. Keep separate cancellation
signals and recovery directories even when sharing a budget.

Use the tracked artifact entry point with the same arguments as
`generate_artifact_cancellable` plus a final synchronous callback.

```rust
let ledger = renovo::sandbox::inspection::Ledger::open(directory)?;
let proposal = renovo::sandbox::inspection::generate_tracked_artifact(
    image, job, manifest, previous_lock, limits, cancellation,
    |entry| ledger.record(entry),
)?;
```

The callback receives only the random container name and pinned image ID.
It cannot see the manifest, job paths, arguments, workspace, credentials or
lockfile through this interface. Each successful callback creates one 0600
record containing the format version, name and image ID. It synchronizes
both the record and its directory before allowing launch. The directory is
pinned by descriptor. Replacing its original path does not redirect writes.
A duplicate name, malformed or partial record, link, unexpected owner or
permissions, or a 129th launch blocks admission. Storage errors hold the
job and leave any partial record untouched.

After an interruption, reopen the same private directory and call
`ledger.inspect()` to check the recorded names and images. An empty ledger
returns an empty result without contacting Podman. If the supervisor also
saved full IDs, pair `ledger.entries()` with those IDs and call
`inspect_registered` directly. The ledger is append-only through this API.
It records launch intent, including jobs that failed to start or already
finished. It never deletes records or removes containers. Retention,
directory rotation and reconciliation with job ownership remain operator
responsibilities. File permissions and advisory locking cannot protect
against another writer running as the service account.

### Recovery from the command line

On Linux, provision a fresh supervisor-owned mode 0700 directory for each
batch outside the checkout and all worker mounts. Pass its path as the only
argument to `renovo tracked-artifacts` and supply the normal `artifacts`
request on stdin. The command refuses a nonempty ledger and returns the
same validated files as the untracked operation. After the supervisor exits,
`renovo sandbox-status` with the same directory reports schema 1 and counts
for absent, running, paused, exited and other containers. An absent container
does not establish whether a job ever started or succeeded. Never publish
a partial batch based on those counters. Retain records for inspection
and use a new directory for a retry.

### Supervisor restart acceptance

The Linux test `status_process_requires_the_supervisor_to_release_the_ledger`
runs the production status CLI before and after releasing an empty ledger.
It needs no Podman service. To exercise interruption on a dedicated rootless
account, provision the static BusyBox image described above and set
`RENOVO_TEST_IMAGE` to its full local image ID. Run the following command.

```sh
cargo test --locked --test oci interrupted_supervisor_leaves_a_readable_record_until_runtime_cleanup -- --ignored --exact --test-threads=1
```

The first disposable supervisor records an intent and cancels it before
launch. It then starts a bounded sleep under a second name. The controller
checks the active ledger lock and interrupts only its own child after
matching the expected image and unique marker. A fresh `sandbox-status`
process must report one absent job and one running job. The test also
checks the independently observed full container ID and waits for Podman
auto-removal. A second status process must then report two absent jobs.
A replacement supervisor retries the cancelled BusyBox command in a new
ledger, using a new container name and leaving both old records intact.
The test never asks Podman to remove a container. It covers supervisor
loss with the runtime still available. Host reboot, storage loss and
automatic resumption of interrupted work remain untested.
