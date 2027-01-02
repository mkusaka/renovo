# Changing a Renovo provider

Use Linux for this walkthrough. Start from a clean checkout with a
reviewed lockfile, the local Ohm Rust toolchain, mold, cargo-nextest,
Git, a native C compiler (`cc`) for the Linux process fixtures and
Python 3.11 or newer. The hosted jobs use upstream Cargo.
Check the compiler and linker selected by your shell before building.

```sh
rustc --version
cargo --version
mold --version
cargo nextest --version
export RUSTFLAGS="-C link-arg=-fuse-ld=mold"
cargo build --locked --bin renovo
target/debug/renovo plan < fixtures/mixed.json
target/debug/renovo patch weekly < fixtures/mixed.json
```

For an ordinary offline contributor replay in a fixed recovery
environment where only the official Rust toolchain is present, run the
same locked ordinary test targets with standard Cargo and report that
runner explicitly. This is not a substitute for the final required
nextest, independent proof, or release-gate evidence. The built preview's
documented normal contributor path can be checked outside the checkout
with [the ordinary distribution walkthrough](docs/distribution-onboarding.md).

Expect the `weekly` group to contain separate Bundler and npm jobs in
`api` and `web`. The patch prints both replacement files. The sample
gem becomes 2.1.0 and the npm package becomes 1.1.0. Neither command
runs a package manager or changes the working tree. Use synthetic
fixtures for development. Real snapshots, patches and branch names can
reveal private repository contents.

## Choose the integration point

| Input | Code to inspect | Scope of the change |
| --- | --- | --- |
| A version in a manifest | [Locator and editor](src/providers.rs) | Identify a declaration and its exact source range |
| A registry response | [Native provider](src/protocol.rs) and [registry](src/registry.rs) | Parse supplied response bytes for a datasource |
| An external provider | [Protocol](docs/protocol.md) and [interoperability](docs/provider-interop.md) | Compare versioned requests and replies with the native implementation |
| A generated file or shared lock | [Workspace rules](docs/workspaces.md) and [lockfile checks](docs/lockfile.md) | Identify the owner and independently verify the complete proposed change |

A parser does not authorize registry access, worker execution or
publication. Keep those decisions separate. Preserve the unsafe-code
ban and use static dispatch in the native path.

## Add a literal manager or extend its grammar

1. Start with a failing extraction example in `tests/`. Record the exact
   manager, datasource, package name, file and version. Add an adjacent
   declaration with the same version so a global replacement will fail.
2. Route the narrowest file pattern in `locate`. Follow the
   [TOML scanner](src/providers/catalog.rs) for a parser that preserves
   byte ranges. Validate the original literal against the parsed value.
   Avoid inferring an editable range after unescaping or interpolation.
3. Test the edit through `providers::edit`. Check all surrounding bytes,
   re-extract the new value and reject a stale request. Include ambiguous
   declarations, malformed input and an unrelated file. Include workspace
   membership when ownership affects the result.
4. For a new literal manager, add its identifier to `MANAGERS` in
   [the matrix test](tests/provider_matrix.rs), one synthetic file and
   a release in [the manifest matrix](fixtures/provider-matrix.json).
   Each release datasource needs a [registry response](fixtures/registry-matrix.json).
   Keep artifact-only adapters in the [boundary tests](tests/provider_boundaries.rs)
   and demonstrate that a direct patch or an unrelated lookup remains denied.
5. Document supported and rejected forms in [the format guide](docs/providers.md).
   If the inventory changed, run `python3 -B scripts/provider_inventory.py --write`
   and review the generated diff. An extra identifier alone establishes
   no behavioral equivalence.

## Verify and review

Run the focused checks from the repository root, followed by the
[workspace checks](README.md#try-it).

```sh
python3 -B scripts/provider_inventory.py
python3 -B scripts/dependency_review.py
python3 -B scripts/contract_acceptance.py --binary target/debug/renovo
python3 -B scripts/upstream_refresh_replay.py
cargo nextest run --locked --test provider_matrix --test provider_boundaries --test provider_interop
```

If the matrix check reports a missing registry fixture, compare each
release key's datasource with the response keys. If a replacement
touches another declaration, inspect the source span and the identity
checked by the editor. Keep incomplete discovery on hold. A forced
update can hide the actual mismatch.

For a change in upstream behavior, follow the [inventory review](docs/upstream-review.md)
and [reference comparison](docs/oracle.md). Record the pin, affected
inputs, expected differences, skipped checks and measured costs in the
[ledger](docs/progress.md). Review workflow changes with `pinact run -u`
and inspect every action revision in the diff. Keep credentials, local
paths and private fixtures out of public changes and logs.

Use the [security model](docs/security.md) when a proposal crosses a job
boundary. A new network operation needs an explicit scoped grant and
denial coverage. A passing parser test leaves these permissions unchanged.
See [release review](docs/release.md) for separate distribution controls.
