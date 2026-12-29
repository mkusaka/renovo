# Implementation log

## Git and configuration

The local Git integration test created a branch in a temporary repository, repeated it without another commit, rejected a different base and changed manifest, and verified both the dirty working file and the staged blob survived. The snapshot reader also returned the committed bytes while the index differed. These tests used ohm-rust and mold. No remote PR was opened.

The planner now takes supplied preset snapshots, recognizes a subset of named presets, and matches regular expressions, globs, file and version selectors. Custom regex managers edit just the selected version capture. They share the plan and validation path with native managers. Full template compatibility and JSONata remain outstanding.

## Isolation and CI

The earlier workflow failed the Podman preflight with NotRootless. The old Go template could not distinguish missing fields from a failed isolation check. The preflight now requires a successful JSON response, a true rootless flag and cgroup v2. Verification requires a provisioned runner. No fallback to a native worker is allowed.

The curl loopback test first failed on a response without explicit framing. Adding Content-Length to the local TLS fixture made both the authenticated metadata read and redirect rejection pass. The real client still rejects redirects and requires verified TLS. The separate container artifact path remains offline. Neither test establishes transparent authenticated egress from a package manager.

## Local validation rules

Run the full locked workspace suite after changes. Record local results separately from the GitHub Actions run and distinguish ignored tests from passed tests. The release gate remains closed until the outstanding work in progress.md has evidence.
