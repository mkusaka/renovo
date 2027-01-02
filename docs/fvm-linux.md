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
