# Manifest fuzzing

This is a separate Cargo workspace so normal Renovo builds do not compile libFuzzer.
The target consumes raw UTF-8 documents. It tries all five manifest readers, exercises
up to four edits per reader with a fixed version and an input-derived replacement, and
checks that successful fixed-version edits still parse. Unsupported inputs and
ambiguous edits may return errors. Neither network access nor credentials are needed
by the target.

One in sixteen leading-byte values also selects a planning snapshot.
The next 512 bytes supply a key suffix, including invalid UTF-8,
quotes or control characters. The harness constructs a valid map with
an escaped key and repeats the same case with a second wire spelling
of that key. It requires acceptance of the first and rejection of the
second across files, releases, sources, presets and both levels of
publication times. This exercise never starts a lookup or applies a
plan. The separate snapshot tests cover the streaming decoder.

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

A first line of `@route` selects the credential-free route validator.
For every accepted frame the callback inserts a bearer field, a duplicate
job key with an escaped spelling and trailing data in separate trials.
Each must fail. The generator includes npm and Docker routes in both
authorization modes. It never supplies a token or opens a transport.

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

## npm, pnpm, Yarn Classic and Bun lock checks

The `locks` callback runs the production in-memory manifest reconstruction,
batch receipt and payload validator, shared workspace validator, pnpm
leaf proposal and Yarn Classic and Bun graph checks. It
does not start Git, a package manager, a shell, a registry client or any
other process. All manifests, graph records and receipts are synthetic.
The byte sample is opaque input with a gzip prefix and a precomputed
SHA-512 digest. The callback never decompresses it.

One selector byte determines which value to replace. The remaining bytes
must be UTF-8. A single final newline is optional except for the exact
pnpm lockfile bytes, whose final newline is significant. The entire input is
limited to 8,192 bytes.

| Selector | Mutated input |
| --- | --- |
| `b`, `w`, `r` | Independent candidate lock, shared candidate lock, workspace root manifest |
| `p`, `i`, `u` | Encoded package bytes, integrity, resolved URL |
| `f`, `m`, `n`, `v` | Payload manifest path, manager, package, version |
| `s`, `h` | Second member receipt path, observed revision |
| `G`, `Y`, `B` | Shared synthetic manifest for both graph verifiers, Yarn lock, Bun lock |
| `P`, `A` | Exact pnpm v9 lock bytes, synthetic pnpm archive data |
| `J`, `K` | Yarn Classic and pnpm v9 development pin preview requests |

The callback checks exact field binding against a fixed valid candidate,
requires complete lock coverage, compares deterministic workspace replays,
and checks valid seeds. It intentionally permits equivalent JSON formatting.
The cyclic Yarn and Bun fixtures cover merged selectors, a scoped nested
package and an absent optional peer. For accepted graphs the callback
checks reachability counts and digest field totals. The pnpm path checks
the exact reconstructed file pair, preservation of the deduplication
setting and refusal of missing archive evidence. Run
`cargo test --locked --test locks_fuzz_smoke` for deterministic seed
mutations and size boundary checks. Copy the seeds into a fresh
directory so libFuzzer can add cases without modifying the tracked examples.

```sh
mkdir -p fuzz/corpus
cp -R fuzz/seeds/locks fuzz/corpus/locks
cargo +nightly fuzz run locks -- -seed=99127 -runs=8192 -max_len=8192 -timeout=10 -rss_limit_mb=384
```

For the original 12 seeds, a local run using Ohm Rust, mold, the locked libFuzzer
dependency and LLVM sanitizer coverage completed 8,192 inputs from the
12 synthetic seeds in 62 seconds. The driver reported 3,998 coverage
counters reached, 7,309 features and 40 MiB RSS. The Renovo library and
callback were instrumented. AddressSanitizer was disabled and external
dependencies were uninstrumented. No crash was reported in this bounded
run. This is a parser and validation check, with no archive installation
or live transport coverage.

A focused local run of the expanded 17-seed corpus completed 32,768
iterations in 13 seconds with 33 MiB reported RSS, seed 99127 and no crash.
That run used an Ohm Rust test driver with mold, the locked libFuzzer
runtime and LLVM coverage on the callback and graph and pnpm modules.
It reused compiled dependencies and earlier npm validation code without
coverage instrumentation. AddressSanitizer was disabled. The workflow
runs the full target separately with nightly Rust.

For npm, the manifest target compares the complete reconstructed patch
against consecutive public single edits, including whether either path
declines. It selects at most four distinct package names and can reverse
their order. A bounded synthetic two-pin input derived from the same bytes
exercises the fast path even while the fuzzer is learning the structure
of raw JSON. These cases vary version width, a scoped alias, whitespace
and CRLF. The deterministic smoke corpus also includes an ARG-based image
reference. This comparison does not grant permission to publish a patch.

For each accepted development pin preview the harness feeds the emitted
manifest and lockfile back into the same reader. It requires zero further
pins and byte-identical files. Two complete synthetic request seeds must
each reach a one-pin result during the smoke test. This check uses no
registry credentials and executes no project code.

The 19-seed local callback campaign completed 8,192 runs with seed
99127, 560 counters, 788 features and 32 MiB reported RSS. Ohm Rust
and mold linked the locked libFuzzer runtime. Coverage instrumentation
applied to the callback, with the Renovo library and dependencies reused
without it. This run had no AddressSanitizer instrumentation. The separate
nightly workflow exercises the complete target.

The manifest target also generates npm paths from up to sixteen segments.
A direct directory model checks default dependency exclusions, lookalikes,
root resets, npm overrides and Bun isolation. The target supplies no
releases and uses the presence of a missing-release warning to detect
whether the planner attempted lookup. This checks the native policy
independently of the separate pinned Renovate comparison.

### Release series checks

The manifest callback also tests stable npm candidates in one group.
Each byte encodes a three-part release with two bits for the major
offset and three each for minor and patch. Comparing the raw bytes
orders the releases without using the planner's version parser.
The oracle walks the bytes in descending order and keeps the first
release in each requested series. It compares all resulting pins and
rejects duplicates, missing series or a changed source dependency.

The deterministic smoke test runs the 16 combinations of major, patch
and multiple-major or multiple-minor splitting, both release orders and
eight input sizes including 31, 32 and 33. The fuzzer can vary all 64
candidate bytes without depending on the syntax of a package manifest.
This models stable exact pins and does not cover ranges or release ages.

## Additional bounded control and catalog inputs

The manifest target also recognizes the `@lifecycle` seed and replays the
production read-only lifecycle evaluator. Accepted inputs must be named
records, return a deterministic report at the exact supplied base and
withhold dashboard changes for incomplete state. A repeated escaped
base key or trailing document is rejected. No SCM transport or merge
execution is supplied. The ordinary lifecycle test covers the same seed
with deterministic byte mutations.

The `@quay-pages` registry seed covers a complete two-page synthetic
catalog with one repeated tag. An independent forward-position model
checks last-observed ordering and uniqueness; removing the last page
or substituting another package must reject the catalog. It does not
perform any registry request or authorize a follow-up page.

The lock target accepts `N` and `C` synthetic NuGet proposal seeds for
the default lock and a reviewed central props path. The accepted patch
changes only the matching project and lock, never the supplied props.
The callback checks deterministic replay, wrong group and base holds,
false-leaf receipts and stale replay after accepting the proposed bytes.
The seeds contain only deterministic inert package archives. No package
is installed, unpacked, downloaded or published by the fuzz target.
