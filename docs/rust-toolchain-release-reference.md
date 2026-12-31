# Fixed Rust release-channel and toolchain source review

Pinned reference `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, actual source
`rust-toolchain` extractor, `rust-version` datasource, `rust-release-channel`
versioning and lookup/literal edit against a caller-independent inert
`manifests.txt` fixture. All inferred release availability is synthetic, not a
live rustup or registry observation. The actual source request is
`https://static.rust-lang.org/manifests.txt` and its public cache key is the
registry root. The old native ordinary runtime fixture labels the source
`rust`, a narrower legacy alias, not evidence of the actual source identity.

Reproducible source result: **24 profiles, 11 release rows, 25 actual lookup
updates with exact manifest preview, 18 direct versioning controls**. The
fixed result digest is
`6c7905b3e219cc5140f71746163d4cb7acd60ecbab56a65fe9ef7cf4ed910dcc`.
The actual datasource discards dated `stable`/`beta` aliases, maps `nightly`
rows to date-qualified nightlies, and for duplicate numeric release labels
retains the **last observed date**, not the chronological maximum when source
rows are intentionally out of order. The parser's upstream permissive URL
suffix matching is not a native authorization rule.

Important observed distinctions:

* `1.82.0` selects highest same-major stable exact label and highest major;
  `1.82` resolves its actual matching latest patch but ordinary replace
  retains two-component manifest precision. Explicit `pin` first produces
  exact current and then separate ordinary replace candidates, not exact
  ordinary values as a side effect of pin.
* Named `stable`, `beta`, `nightly` have resolved source currents but no
  ordinary replace edits. Explicit pin can produce the exact resolved release.
* Numbered beta can advance to stable. A beta range can select a stable target
  while the literal output remains `-beta`, so source-selected release and
  manifest value are separate. No artifact/target existence may be inferred
  from the preview.
* Dated nightly matching ignores date for range matching, while a present
  exact dated release wins current resolution; absent date can resolve to the
  newest matching nightly with no ordinary update. Nightly major changes at
  the actual source Rust 1.0 boundary 2015-05-15. A dated nightly remains an
  unstable release but is compatible with the same nightly channel.
* Host-specific declarations resolve an unqualified matching source current
  yet cannot use unqualified catalog releases as compatible updates. The
  native candidate will conservatively hold this scope. Numeric stable
  current absent from the catalog can still be the source fallback current
  under replace; do not transplant the Conan missing-current behavior.
* Legacy/TOML source precedence, numeric shared constraints, path dependency,
  unspecified/invalid channel and malformed legacy file are separate.

The native candidate is currently **source draft, native verification
pending**. It keeps caller-attested original file/response/base digests,
canonical official manifest URL rows and strict Gregorian date conversion,
closed single root toolchain file roster, explicit source range intent,
current/target/new value identity, host-specific hold and bounded
release freshness/age status. It produces only read-only in-memory
candidates; no rustup process, tool installation, Cargo resolution, live
registry, execution or Git/publication authority. It is intentionally not a
full generic automatic comparator, arbitrary Rust channel parser, actual
availability proof or source policy implementation. Stale/future/too-young
observations hold the relevant reviewed eligibility; full pending-release
aggregation and source release age behavior are not claimed by the current
source fixture (which has old dates).

```sh
python3 -B scripts/rust_toolchain_release_reference.py /trusted/pinned-renovate
# After compiling the native draft and passing its independent gates:
python3 -B scripts/rust_toolchain_channel_native_oracle.py /trusted/pinned-renovate \
  --binary target/release/renovo
```

## Verified independent native slice, 2026-12-31 UTC

The exact official Rust1.101 isolated new target compiled and ran all
598 selected Nextest tests successfully (13 documented environment skips),
and all-feature scoped Clippy with warnings denied passed. The first direct
pure test exposed a real conservative grammar bug: a malformed short dated
nightly text could fall through as a three-part numeric host suffix. Numeric
nightly prefixes now must parse a full canonical calendar date and host
triples must begin with a lowercase letter; the full targeted set was
rerun without fail-fast and passed. No earlier failed result is treated as
success.

Final immutable review executable SHA-256
`860d717949eb2730068dfc829fef6f8b5b44dbcf2f741bef2cc371d2a0bbaab7`,
official pinned Node source **24 profiles, 11 release rows, 25 exact
source edits, 18 versioning controls**, native 20 admitted source profiles
and 25 exact manifest previews, four source-extraction holds, two
host-specific scope holds, **27 negative controls and five age/freshness/
ordering controls; zero comparison differences**. The fixed source
fixture SHA-256 remains
`6c7905b3e219cc5140f71746163d4cb7acd60ecbab56a65fe9ef7cf4ed910dcc`.
Python source mutation/fixture tests 2/2. This is an independent
read-only finite scope; runtime archive and installation, actual toolchain
execution, Cargo lock/resolution, custom manager/full config and
publication authority remain unverified/false.
