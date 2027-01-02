# Offline FVM updates from Flutter release dates

The [comparison](../scripts/fvm_linux_source.py) runs the pinned FVM
extractor, Flutter datasource, version selection and literal edit
against one synthetic root `.fvmrc` at a time. It supplies Renovate's
archived Linux release index in memory. No Flutter, Dart, FVM or
project executable runs. No SDK, archive, lock or service is accessed.

## Which channel owns the date?

Both the beta and stable rows for 2.5.0 carry the same release hash.
The beta row appears first and has a later date. The source discards
that stable-looking version from the beta channel and uses
2021-09-08T15:47:00.801Z, **not** 2021-09-10T22:05:24.891Z.
Of the 37 archived rows, the datasource returned 36, ten of them
stable. This count precedes any further version deduplication.

Renovate reported dependency `flutter`, package `flutter/flutter`,
manager `fvm`, datasource `flutter-version` and SemVer. The strategy
was `auto` resolved to `replace`. These ordinary cases ignore
unstable releases and set `separateMajorMinor: false`.

| Case | Current | Clock (s) | Delay (s) | Ready edit | Fresh pending |
|---|---|---:|---:|---|---|
| prior-before | 2.10.1 | 1647839258 | 2593800 | None | 2.10.3 |
| prior-after | 2.10.1 | 1647839259 | 2593800 | 2.10.2 | 2.10.3 |
| current | 2.10.3 | 1648869662 | 0 | None | None |
| latest | 2.5.0 | 1648869662 | 0 | 2.10.3 | None |
| before | 2.10.2 | 1648869662 | 2593800 | None | 2.10.3 |
| zero | 2.10.2 | 1648869662 | 2592000 | 2.10.3 | None |
| earlier | 2.5.0 | 1648869662 | 2593800 | 2.10.2 | 2.10.3 |
| after | 2.10.2 | 1648869663 | 2593800 | 2.10.3 | None |

The source retained milliseconds. Adding 30 days plus the default
30 minutes put the two eligibility boundaries at 1647839258.591
and 1648869662.356. Withholding 2.10.3 can therefore still allow
a patch or minor update to 2.10.2. No second edit was ready at
any of the original clocks. Pending labels are source observations,
not a claim of native diagnostic equivalence.

## Evidence and scope

Between 2027-01-02T10:20:10Z and 10:20:17Z, the pinned comparison
completed 16 lookups, 16 in-memory reads and five text edits. The
[fixed response, cases and observations](../fixtures/fvm-linux.reference.json)
have SHA-256 `fe437630adf2f4ef86a1b811f73b4d7eb4e530707ae3c7647bac5d5e8304bfff`.

With Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`
and Node 24.22.3:

```sh
python3 -B scripts/fvm_linux_source.py \
  --node "$NODE" --reference-root "$RENOVATE" \
  --verify fixtures/fvm-linux.reference.json
```

This is neither a live index nor evidence for other platforms,
flavors, legacy configuration names or prerelease pinning. The
[public Flutter catalog](registry-scopes.md#flutter-release-catalog)
remains separate.

## Native plan and patch

Use `fvm_linux` with a single root `.fvmrc` containing one exact stable
pin. Supply `time.now`, an empty `releases` map, and set
`separateMajorMinor` to false. The `fvm_linux` object takes:

- `observed_at`: UTC seconds, not later than the plan clock;
- `query`: `{"packageName":"flutter/flutter","registryUrl":"https://storage.googleapis.com"}`;
- `responses`: the supplied Linux index keyed by its full URL, as in the
  [fixed observation](../fixtures/fvm-linux.reference.json).

The native reader selects stable records before matching names and
dates. The Linux archive field identifies the platform. It never opens
the archive. The current stable hash must agree with the highest
stable version. A missing stable publication date or conflicting
stable records hold both commands. Positive milliseconds move the
first eligible whole second forward one tick. This route does not
extend the legacy provider, SDK discovery, lock or publishing workflows.

The [CLI comparison](../scripts/fvm_linux_native.py) matched all eight
ready-selection decisions and five exact edits (21 commands including
fresh scans). Four fresh source scans reported a pending 2.10.3;
only the absence of further **ready** edits was compared. The old
whole-second label inputs stayed byte-identical across 23 command
pairs, as did the separate ten-label Flutter inventory. These are
regression controls, not the source oracle.

Truncating timestamps changed the decision in three of eight cases:

- `prior-before`: supplied `no edit`, legacy `2.10.2`.
- `before`: supplied `no edit`, legacy `2.10.3`.
- `earlier`: supplied `2.10.2`, legacy `2.10.3`.

Unchanged NuGet V3 behavior was checked separately across 67 pairs
(32 supplied, 34 normalized and 1 inventory).

To replay against the pinned checkout with two local executables:

```sh
python3 -B scripts/fvm_linux_native.py \
  --reference-root "$RENOVATE" --binary "$RENOVO" --legacy-binary "$PREVIOUS"
```

## Verification

A separate focused library test verified the stable 2.5.0 timestamp
despite the same-version beta row, plus both 2.10.x release timestamps
(one passed, 674 other library tests filtered out). Its log SHA-256 is
`606ef24f9afe96ddb3a436112cb1eafc77b3a585db46776f899d979d3f6514c8`.

The run started at 2027-01-02T10:41:25Z on official Rust 1.101.0
with mold and one build job. Formatting, 32 tests in 6 selected suites
(`cargo test`, none ignored or filtered), strict all-target/all-feature
Clippy and the offline debug build passed. The archived candidate
was restored and compared byte for byte to the compiled executable.
The earlier executable was independently restored and verified.

The baseline is the preceding NuGet V3 debug build with the same
production tree as the source-only parent.

- Candidate `568b4fbbcba89d7b76fe5267320b69176fa0f125b5dd982709a28c3bf00d61c5`,
  source tree `270ce3bec0567ccf7255a560434fde9f2a6616e8cabb92317ff0a8416f456b73`,
  binary SHA-256 `fc1fea1b7bc8ecf2eab958ef456159f299f65cf8d2de4064751b4e8340d146f7`,
  gzip SHA-256 `84dbd057a946ddb379f63659ec7395b95aad1d93fb992b4cbbee5556212fa0da`.
- Parent `7b8bf073232e435152c8ad9c8ccc27fd043d293dce4e28ea5df16ce5a7bf57bb`,
  source tree `b22b9b3e17074f3780a4e9fb6ecea0f6a693acc4e0e79bc7698152952d657786`,
  baseline binary SHA-256 `c0ff6620286a0fa6a6341bc2941ade80f769e4b31701101ba207872ad512fec5`,
  gzip SHA-256 `ed5d98fc82f8ddc8792c54a7c5647c7689b3c4b601364ce46d85978ea3441d5f`.
- Cargo test log SHA-256 `716f547016b9360daac12431a1556e0705d8653e5c74488ccc5989cac59467d6`.
- Clippy log SHA-256 `6e373d98ad09b3d542f175642cf6defd34f0c377e14b0592ca4dcbe53eec1344`.
- Native comparison SHA-256 `b4edd053efaf5cce21dec79991600a0a397c90c8605d92dee2e5f95c429984ac`.
