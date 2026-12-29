# Offline sandbox

The supervisor supplies the complete local image ID and chooses the in-image executable. The launcher requires rootless Podman with cgroup v2. The administrator must provision delegated controllers and a clean service account without default mounts, hooks, environment injection or registry credentials. Never accept runtime settings, image IDs or credentials from repositories. Use trusted images free of embedded secrets.

Podman is invoked without image pulls, networking, HTTP proxy inheritance, image volumes or container logs. Both code paths request a read-only root, a 32 MiB private temporary directory, a nonroot UID, no capabilities, no new privileges, private namespaces, and CPU, memory, process and runtime limits. The host environment is cleared except for a fixed system command search path and the service account's home and runtime directories. There is no native fallback. The runtime timer covers the container. A separate wall-clock supervisor also covers the Podman preflight, startup, attached I/O and exit.

## Status-only probe

`run_offline` disables standard streams and returns only success or a coarse error. Given a preloaded local image with a static BusyBox executable, set `RENOVO_TEST_IMAGE` to its complete local image ID with the sha256 prefix. Run:

```sh
cargo test --locked --test oci offline_jobs_are_unprivileged_and_disposable -- --ignored
```

The probe checks the effective user and group, loopback-only networking, read-only root and separate writable temporary storage across two invocations. It does not verify resource controller enforcement or concurrent workspace access.

## Single-manifest artifact jobs

`generate_artifact` accepts a job, original manifest and optional previous lockfile. It reconstructs edits with the provider, passes content through stdin and collects a bounded UTF-8 lockfile from stdout. No repository directory or host cache is mounted. Manifest and lockfile sizes are limited to 8 MiB each. The edited manifest is newline-terminated in temporary storage. The runner rejects inputs containing the protocol delimiter. Repository content never becomes shell source.

| Manager | Offline operation | Result |
| --- | --- | --- |
| npm | Install in lockfile-only mode with lifecycle scripts disabled | package-lock.json |
| bundler | Resolve using locally available gems | Gemfile.lock |
| cargo | Regenerate using a synthetic library target and offline index | Cargo.lock |

The trusted image must supply a shell, core utilities, the package manager and any required cached artifacts. A Job can update only one manifest in this runner. Workspaces, path dependencies and private downloads require further support. The returned artifact has basic shape checks only. It remains untrusted and must not be automatically published. No credential gateway is attached to these jobs.

For an additional integration test, preload a trusted Node.js image with npm, sh, mkdir and cat. Set `RENOVO_NPM_IMAGE` to its full sha256-prefixed local ID. The fixture uses an existing locked dependency so no downloads are necessary.

```sh
cargo test --locked --test artifact -- --ignored
```

## Deadlines and cancellation

`run_offline_cancellable` and `generate_artifact_cancellable` accept a final shared `&Cancellation` parameter. Create a new `Cancellation::default()` for each job, clone it for the controlling thread, and call `cancel()` to signal termination. The original entry points use the same supervisor with a fresh unsignaled token. An expired or cancelled job cannot return an artifact.

On Unix, nonblocking local sockets let the supervisor check the deadline and cancellation during both reads and writes. The deadline begins before Podman preflight, after any in-process manifest preparation. Polling sleeps for at most 10 ms between checks. Every container receives a random supervisor-selected name. On failure the supervisor terminates and reaps any running client, then requests forced removal of only the named container with an independent five-second cleanup deadline. A cleanup failure returns `CleanupFailed` and requires operator attention. Container auto-removal and the runtime timeout remain enabled. Unsupported platforms return an error.

The deadline does not make process creation, OS-level kill or reaping interruptible. A supervisor crash still requires external orphan monitoring. Unit tests exercise blocked input and output, expiration, explicit cancellation and output limits against local Linux processes. Container cleanup must also be tested on a provisioned runtime.

## Batch supervisor

The `artifacts` command consumes a trusted schema 1 JSON object. Supply a planned `group`, original `files`, `capacity_mib`, a `workers` limit from 1 to 16, and a `managers` object mapping each manager to `image`, `memory_mib` and `timeout_secs`. Only the operator selects these settings. Split release metadata acquisition into separate one-shot lookups. Worker images and snapshot inputs must be credential-free.

FIFO reservations cover active worker memory limits. Each invocation sends just one manifest and optional old lock to each disposable container. A batch has at most 128 jobs. Results are ordered by path and capped at 32 MiB in total. Errors discard the group and signal active peers to cancel. The process still needs memory for the snapshot, pending work, I/O and Podman itself. Use an external service budget for those costs. The returned content is untrusted and must pass independent validation before publication.
