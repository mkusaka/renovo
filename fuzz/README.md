# Manifest fuzzing

This is a separate Cargo workspace so normal Renovo builds do not compile libFuzzer.
The target consumes raw UTF-8 documents. It tries all five manifest readers, exercises
up to four edits per reader with a fixed version and an input-derived replacement, and
checks that successful fixed-version edits still parse. Unsupported inputs and
ambiguous edits may return errors. Neither network access nor credentials are needed
by the target.

With a nightly Rust toolchain and cargo-fuzz installed, run from the repository root:

```sh
cargo +nightly fuzz run manifest -- -max_total_time=60 -max_len=65536
```

Seed `fuzz/corpus/manifest/` with synthetic raw manifests, one file per example.
Include nested JSON, inline TOML dependencies, quoted gem declarations, image tags,
and workflow step references. Do not use private manifests, credentials, or registry
responses. For a reported input, replay with
`cargo +nightly fuzz run manifest fuzz/artifacts/manifest/<artifact>` and reduce the
case to a public regression test before sharing. A clean run is bounded evidence,
not proof of parser correctness or Renovate parity.

For a deterministic smoke run without nightly or libFuzzer, run
`cargo test --locked --test fuzz_smoke` from the repository root. The smoke
test exercises the same input function on synthetic manifests and their
mutations. It provides no sanitizer or coverage-guided instrumentation.

## Registry responses

The registry target reads a UTF-8 datasource line, a UTF-8 package line,
then raw page bytes. It runs both the normal and package-scoped parsers,
checks release ordering, deduplication, string bounds and deterministic
scoped replay. Inputs larger than 64 KiB are skipped. The callback has
no network or credential dependency.

Seed a new corpus from the checked-in synthetic pages. The script refuses
to overwrite an existing directory. From the repository root, run the
following with nightly Rust and cargo-fuzz available.

```sh
python3 -B fuzz/seed_registry.py fuzz/corpus/registry
cargo +nightly fuzz run registry -- -seed=51203 -runs=32768 -max_len=4096 -timeout=10 -rss_limit_mb=384
```

The ordinary test `cargo test --locked --test registry_fuzz_smoke` invokes
the same callback over the matrix with altered package identities, malformed
bytes and truncations. The corpus must contain only synthetic data.
