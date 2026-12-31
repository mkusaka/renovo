# Reviewed Swift exact pin preview

`verify-swift-lock GROUP BASE_SHA` returns a read-only proposed file map
for a deliberately limited GitHub HTTPS exact-version manifest and its
single sibling `Package.resolved`. This command does not execute SwiftPM,
resolve a Git tag, authenticate Git objects, perform a Git write, publish
or change ordinary solver companion holds. It is an independent native
artifact projection, not a Swift package resolver or installation
certification.

## Input and authority

The schema-1 JSON request contains the base `revision`, exact ordinary
native-shaped `group`, a two-entry `files` map (one `Package.swift` and
one sibling `Package.resolved`), caller-attested `tracked_paths` roster of
the project, `source_sha256` and `replacement_sha256` maps covering both
files exactly, and one independent `trusted` source/version/revision
receipt per selected dependency. The CLI compares the revision and group
name. It requires lower-case nonzero full Git object identifiers and
full SHA-256 digests. A receipt has:

- `package`: exact dependency name from the native extractor, preserving
  the declaration's spelling (for example `Org/Widget`);
- `source`: normalized lower-case canonical HTTPS GitHub repository
  identity without the optional `.git` suffix;
- `old_version`, `new_version`: exact stable three-component versions;
- `old_revision`, `new_revision`: distinct full 40-hex commit IDs.

The supervisor must independently authenticate both referenced revisions
and the exact tag-to-object mapping, obtain the original file and complete
tracked roster, and approve the expected exact replacement digest. The
read-only command does not establish that the caller's path roster
matches a committed tree, or that a supplied object identifier belongs
to the repository. It never grants branch or remote authority.

## Accepted grammar and byte guarantees

The closed native subset admits a tools-version header, `import
PackageDescription`, one targetless literal `let package = Package`
expression with a name and exact HTTPS GitHub `.package(url: ..., exact:
"...")` declaration list. There may be up to 64 distinct repository
and package identities. The existing native extractor must independently
return precisely the same declarations. Stable upgrades must be
strictly increasing. The whole supplied roster is bounded, with case-folded ancestor and
file/directory aliases, portable device names, other Swift manifests,
SwiftPM configuration, and additional `Package.resolved` suffixes held.
The alias check is capped at 32 components per path and 2 MiB of
exact/folded prefix bytes. Arbitrary Swift code, target bodies,
multiproject or registry-backed inputs, traits, `from:` and range syntax,
ambiguous source aliases and unsupported manifest forms remain held.

Lock JSON must be strict, duplicate-key-free version 2 or version 3,
with the version-three origin hash in canonical full hex form. Every
pin is a `remoteSourceControl` HTTPS GitHub version/revision record.
Manifest and lock source roster must agree bijectively, including all
untouched exact pins; absence, duplicate source/identity, branch-only or
transitive/registry pins, stale exact from-version and unknown schemas
hold. Byte edits are confined to validated raw manifest version spans
and the corresponding raw lock version/revision spans. The verifier
reparses both full results, checks every target and untouched entry,
requires exact replacement SHA-256 and copies all non-target spans
verbatim. This includes newline/spacing and the version-three origin
hash. Preserving that origin hash matches the pinned artifact updater
but is **not** proof that an actual SwiftPM lock restore will accept it
after a manifest change; no SwiftPM solver is run here. A future
write-capable mode must establish that separately.

The pinned Renovate Swift manager has materially wider semantics: it
searches all tracked paths ending in `Package.resolved`, matches URL or
registry identity, and uses exact current-version matching only for
single-version declarations. It can edit every matching tracked lock,
handle registry-only version updates, use range constraints, and fall
back to a version edit if no new source-control digest is obtained.
This native preview deliberately holds those broader or weaker-authority
cases instead of treating them as verified writes. In particular, even
an accepted preview cannot enable generic patch, local branch, stage or
restore of a Swift manifest by itself.

## Reproducible pinned comparison

```sh
python3 -B scripts/swift_exact_pin_oracle.py /trusted/pinned-renovate \
    --binary target/release/renovo
```

The fixed source oracle validates the existing reference archive/source
pin, uses the actual Swift extractor, versioning, generic dependency
editor and `updateArtifacts`, injects only the synthetic tracked-path
roster, and reads synthetic manifest/lock files in isolated temporary
directories. A supplied synthetic new digest disables actual lookup.
There is no registry access, live project, package code, SwiftPM worker
or external publication. The source-only reference run matched all
nine fixtures: four exact paired outputs (v2/v3, one or two selected
pins, shared old version with untouched pin, nested paths, compact or
SwiftPM-style JSON, CRLF manifest), one stale exact-from case where the
pinned artifact leaves the lock unchanged, and one multiple-tracked-lock
case where the pinned artifact edits both locks, one range declaration
where the pinned artifact updates a pin at a different previous
version, one registry-only pin where the pinned artifact changes the
version with no revision field, and one cross-protocol source URL
where the pinned artifact matches the SSH/SCP lock origin to the
HTTPS declaration. The last five cases are deliberate native holds.
Native byte equality, existing ordinary write holds and unchanged
replan results are checked separately.

## Native verification record

At coexisting Swift and Go native source `4a1c4ccf`, the official stable
Rust 1.101.0 focused Nextest run passed 60/60 across eight integration
targets and the two new selected library tests. The 550 skipped cases
were the other filtered library tests and one pre-existing locked-offline
worker case. Focused all-feature Clippy with warnings denied, formatting
and diff checks passed. The exact native debug executable SHA-256 was
`cc1406a608cabece2ea767537626ac31bf7552c8ba02ad9e032021234feab475`.

The pinned actual source oracle replayed all nine inputs; the same
immutable native binary matched all four admitted manifest/lock pairs
byte for byte, held all five deliberately wider cases, held all four
ordinary patch attempts, and produced four empty replans. The native
regressions also exercise rebinding digests around unsupported grammar,
stale or mismatched full revisions/identities, duplicate/aliased
rosters, wrong source/target digests, unreviewed pins, and no-input
absent-command denial. The [separate Swift lookup audit](swift-versioning-reference.md)
also replayed 20 actual reference cases with the combined native legacy
observations unchanged. This is a read-only exact-artifact preview,
not actual SwiftPM resolver or publication evidence.
