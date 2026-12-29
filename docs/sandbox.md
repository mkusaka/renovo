# Offline sandbox probe

The library exposes a status-only smoke probe for a preloaded image on a trusted Linux supervisor. The supervisor supplies a complete local image ID, an absolute executable path inside the image and its arguments. The launch spec requires a rootless Podman installation with cgroup v2. The host administrator must provision delegated controllers and a clean service account without default mounts, hooks, environment injection or registry credentials. Never accept runtime configuration or the image ID from the repository.

The probe disables pulls, networking, HTTP proxy inheritance, image volumes, container logs and terminal I/O. It requests a read-only root, a size-limited private temporary directory, an unprivileged UID, no capabilities, no new privileges, isolated namespaces, and CPU, memory, process and execution limits. The host environment is cleared except for a fixed system command search path and the service account's home and runtime directories. The launcher returns only success or a coarse error. External arguments follow the pinned image. No native fallback is available.

## Verification and remaining work

Unit tests check construction of the argument vector without launching a container. Runtime isolation, controller enforcement and compatibility with specific Podman versions still require a provisioned Linux runner. The timer applies to the running container. A supervisor watchdog and orphan cleanup must also handle runtime startup or teardown stalls. This probe does not yet ingest source files, return patches, run package installation jobs or connect to a credential proxy. These require separate authorization and integration tests before use with untrusted repositories.
