# Reviewed local Gradle catalog and verification metadata lifecycle

`stage-check-gradle GROUP BASE_SHA TREE COMMIT` and
`restore-gradle GROUP BASE_SHA TREE COMMIT` independently rerun the
same complete exact [artifact catalog/XML receipt](lockfile.md#gradle-catalog-verification)
as the existing `verify-gradle` and `branch-gradle`. Only that
distinct sealed receipt enters this local authority, not a previously
committed Git tree or ordinary verified patch.

The existing explicit Gradle known-artifact layout is preserved:
the root `gradle/libs.versions.toml` and
`gradle/verification-metadata.xml` are the selected changed pair.
Secondary tracked catalogs, verification artifacts, `*.lockfile`
and `versions.lock` hold according to the existing conservative
whole-tree owner scan. Independently approved original catalog/XML
bytes, complete original/result SHA-256 maps, exact selected JAR/POM
artifact evidence and the same current committed base must match.
This is the recognized committed artifact scope of the existing
explicit branch, not a closed model of every unrelated repository
path, actual Gradle runtime configuration, complete solver graph or
external package provenance.

Typed inspection requires the exact direct live candidate ref and no
recovery ref, matching full base/tree/commit IDs and sole parent.
The entire raw diff must match exactly the two selected regular-file
modifications with unchanged modes and both immutable candidate blobs
must equal the independent proposal. HEAD/ref identity is rechecked
after reading; the result includes `reviewed_only: true` and
`remote_stage: false` and is not a lock or remote authorization.

Typed recovery requires the same complete receipt and immutable inputs,
exact withdrawn direct recovery ref and absent live branch, same exact
diff, parent/tree and bytes. The existing atomic local ref transaction
verifies HEAD, creates the exact original candidate branch, and deletes
that exact recovery ref. The worktree and real index remain unchanged.
A live candidate cannot be restored again, and ordinary branch retries
cannot recreate a withdrawn candidate. Generic `stage-check` and
`restore-local` still hold for Gradle artifact changes even after
reviewed observation/recovery. Local withdrawal stays available. No
Gradle wrapper, package code, registry, JAR execution, credentials,
remote staging or publication is part of this mode.

## Independent reproducible fixture

```sh
python3 -B scripts/gradle_oracle.py --binary target/release/renovo \
  --root /trusted/pinned-renovate --reviewed-local
```

The fixed source catalog comparator and eight inert reviewed JAR/POM
payloads are independent of the local Git lifecycle. Optional
reviewed-local comparison uses SHA-1 and SHA-256 disposable Git
repositories, requires exact committed candidate pair, exact live
and restored observations, withdrawn observation denial, same-commit
retry, held generic stage/restore and unchanged dirty/staged state.
Native negative regressions exercise incorrect candidate paths,
modes, parent/tree/bytes, stale independently valid original source,
malformed evidence and changed base, live/recovery symbolic aliases,
and omitted committed Gradle artifact controls. No actual Gradle
solver is executed or verified. The typed commands have separate
native and fixed source/artifact evidence below.

## Verified native and independent pinned artifact record

At exact source
`b682142b244174e85d43ce97c7a31be39159e977bfa1d8ccacbf837867859e88`
(immutable debug executable SHA-256
`437e69fb0f9f286c29184f2aa457d35cac780ffa6e20c832f6d23e1e6f104669`),
official Rust 1.101.0 private package-clean Nextest passed 107/107
focused tests across fourteen binaries (547 skipped/filtered), including
the new catalog/XML typed local lifecycle and artifact-owner/receipt
negatives, plus existing artifact and local staging/recovery controls.
Focused all-feature Clippy with warnings denied, formatting and diff
checks passed; Python 3.12/3.13 static fixture suites each passed 4/4.

The actual pinned Renovate source recapture with Node 24.22.3 matched
both catalog edits, and the independent artifact comparator verified
all eight inert JAR/POM payloads. Its `--reviewed-local` run compared
two exact local catalog/XML candidates using SHA-1 and SHA-256,
two exact live typed observations, two withdrawn reviewed denials,
two exact receipt-bound local restorations and two restored typed
observations. Generic stage/restore held twice each, generic stage
after typed recovery held twice, withdrawn republish held twice,
both restored commit retries passed and all four attempts to recover
a live candidate held. Dirty/staged state was preserved. The native
regressions additionally checked incorrect candidate paths/modes/bytes/
parent/tree/ref, independently valid but wrong original XML bytes,
invalid artifact receipts and an omitted committed Gradle artifact.
Gradle wrapper invocations remained zero; no solver, package execution,
real remote authority or publication was used.
