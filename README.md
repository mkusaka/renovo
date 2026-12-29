# Renovo

Renovo is an experimental Rust dependency update planner. It accepts an offline snapshot, groups updates across package managers, partitions work by manager and manifest directory, and checks proposed edits in memory. It does not install packages, write files, access private registries or open pull requests.

## Try it

Use the [ohm-rust](https://github.com/astral-experiments/ohm-rust) toolchain locally with its compiler and Cargo tools first on PATH. Linux builds use mold. CI uses stable upstream Cargo.

```sh
export RUSTFLAGS="-C link-arg=-fuse-ld=mold"
cargo run --locked -- plan < fixtures/mixed.json
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo nextest run --locked --workspace --all-features
cargo test --locked --doc
python3 -B -m unittest discover -s scripts
```

The example places npm and Bundler updates in one weekly group with separate jobs. The input is a JSON object of up to 16 MiB. Supply repository-relative file names mapped to text in `files`, a JSON5 configuration string in `config`, and version arrays keyed by datasource and package in `releases`. The output includes job proposals and diagnostics. Treat package names and paths as private. Use synthetic inputs for public reports.

Only a subset of Renovate rules and simple version literals are implemented. Constraints use Rust SemVer semantics. Incomplete scans cannot authorize publication or pruning. Do not run this preview with production secrets.

## Engineering notes

- [Architecture and decisions](docs/architecture.md)
- [Supported formats and omissions](docs/providers.md)
- [Sandbox limits](docs/sandbox.md)
- [Upstream inventory](docs/upstream.md)
- [Oracle comparison](docs/oracle.md)
- [Phase status and release gates](docs/progress.md)
- [Security evidence](docs/security.md)
- [Benchmark method and smoke results](docs/benchmark.md)
- [Budget verification](verification/README.md)
- [Manifest fuzzing](fuzz/README.md)
