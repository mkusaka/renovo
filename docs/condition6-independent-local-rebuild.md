# Independent same-host normal preview rebuild (condition 6)

This is a second local deterministic build on the same host and toolchain, not a cross-host, native ARM64, signing, publication or deployment claim.

The first independently verified local preview was built at exact local commit `751b392818a206cbbf3deb6f70434d6eead1e39c370d87c46c54b5a811210fd0`, tree `209a598e3b59676417ae2c11ff47cf1789711c59c19c802181d55a0d35a4fe22`. Its first ordinary release build completed in 11m30s. The second actual build cloned that exact local repository to a distinct ordinary checkout (`c-condition6-rebuild-751b3928`, no hardlinks), checked the exact commit/tree and clean status, then built offline from an initially nonexistent private Cargo target. The fixed compiler/linker were official Rust/Cargo 1.101.0 and mold 3.1.0, `CARGO_BUILD_JOBS=1`, `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0`. The remap flags had exactly the same normalized source, home, Cargo and sysroot destinations as the first build, with the second checkout's own source prefix. `cargo build --release --locked --offline --bin renovo` completed in 10m48s. Existing positive packaging and preview verification passed, and the two complete files and receipts matched byte-for-byte:

| Artifact | SHA-256 | Exact comparison |
| --- | --- | --- |
| Native x86_64 executable | `c1c55b146046879700943dbeb042d6f2291786bb730fa08e849efb4ca640e601` | `cmp` identical |
| `renovo.tar.gz` | `4db670817648ba4dafdfb4688583b8459c08ae3dda46920d34d13b6c26cf6afc` | `cmp` identical |
| `SHA256SUMS` | `42abda8d730d05736e2faf616be9c90ea9120e54abe606ba28ba82f46e7c2385` | `cmp` identical |
| Embedded CycloneDX lock inventory | `1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40` | Full verifier receipt `cmp` identical, full archive `cmp` identical |

Durable recovery evidence `c-evidence/condition6-rebuild-751b3928`: clone/revision-tree, build flags, release/package logs, retained second binary, verified archive and manifest, receipt, terminal PASS. Second evidence gzip SHA-256 `45c056893b01f0759eaa65da4cf8e99c6c1ce8a5b739c9b107876e2c760483c3`, independently decompressed to the identical executable SHA and compared with the built bytes. The second source checkout stayed clean and only its own generated Cargo output (385.8 MiB) was cleaned. No network, external operation, publication, worker, installation or failure/interrupt test occurred. No additional rebuild was required.

This closes one fixed same-host independent checkout/target reproducibility observation only. The separate existing local onboarding and positive install/upgrade/rollback observations are not replaced by this build check. Current cross-host/platform and external distribution acceptance remain distinct.

[Raw evidence manifest](ordinary-reference-evidence/independent-751b3928-local-preview-rebuild.json)
and [archive](ordinary-reference-evidence/independent-751b3928-local-preview-rebuild.tar.gz)
preserve the independently byte-checked small logs/receipt; binaries
and package archives are excluded from Git and retained locally.
