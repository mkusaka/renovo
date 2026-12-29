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

## Byte-backed batch and shared npm lock admission

The `locks` callback runs the production in-memory manifest reconstruction,
batch receipt and payload validator, and shared workspace validator. It
does not start Git, a package manager, a shell, a registry client or any
other process. It uses only the fixed synthetic npm graph in this workspace.
The byte sample is opaque input with a gzip prefix and a precomputed
SHA-512 digest. The callback never decompresses it.

One selector byte determines which value to replace. The remaining bytes
must be UTF-8. A single final newline is optional. The entire input is
limited to 8,192 bytes.

| Selector | Mutated input |
| --- | --- |
| `b`, `w`, `r` | Independent candidate lock, shared candidate lock, workspace root manifest |
| `p`, `i`, `u` | Encoded package bytes, integrity, resolved URL |
| `f`, `m`, `n`, `v` | Payload manifest path, manager, package, version |
| `s`, `h` | Second member receipt path, observed revision |

The callback checks exact field binding against a fixed valid candidate,
requires complete lock coverage, compares deterministic workspace replays,
and checks valid seeds. It intentionally permits equivalent JSON formatting.
The corpus contains only synthetic data. Copy the seeds into a fresh
directory so libFuzzer can add cases without modifying the tracked examples.

```sh
mkdir -p fuzz/corpus
cp -R fuzz/seeds/locks fuzz/corpus/locks
cargo +nightly fuzz run locks -- -seed=99127 -runs=8192 -max_len=8192 -timeout=10 -rss_limit_mb=384
```

On 2026-12-29 a local run using Ohm Rust, mold, the locked libFuzzer
dependency and LLVM sanitizer coverage completed 8,192 inputs from the
12 synthetic seeds in 62 seconds. The driver reported 3,998 coverage
counters reached, 7,309 features and 40 MiB RSS. The Renovo library and
callback were instrumented. AddressSanitizer was disabled and external
dependencies were uninstrumented. No crash was reported in this bounded
run. This is a parser and validation check, with no archive installation
or live transport coverage.
