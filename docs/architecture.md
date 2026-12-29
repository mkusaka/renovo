# Decision record

Renovo targets Renovate-compatible dependency updates. Keep implementation independent under the existing MIT license. Use upstream as a behavioral reference and avoid copying its code or tests.

## Boundaries

The planner groups changes across ecosystems. A group is an atomic publication decision. Partition it by manager and workspace before running any package tool. An npm job and a Bundler job must never inherit each other's network permissions, writable files, home or package cache. A manifest parent is only a provisional workspace key until shared lockfiles are resolved.

Only the broker may resolve credential references. The trusted proxy binds a job to the exact approved operation before authentication. Never accept a caller-selected credential. Validate every destination including redirects. Disable direct egress and reject unsupported authentication. A read policy tested with a mock transport does not establish network isolation.

Treat worker changes as proposals. Reconstruct expected manifest changes from the original snapshot, validate artifacts separately, and recheck the base before publishing. Never close existing PRs on incomplete discovery.

## Trade-offs

An always-on VM per manager would reserve resources during discovery. Use pure Rust for planning and disposable isolation for tool execution. Compare memory-time, peak memory including children, and wall time before choosing the production backend. Use static dispatch for the transport and serialize only at process boundaries. Preserve a reproducible offline path for regression tests.
