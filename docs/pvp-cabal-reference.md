# Actual fixed Cabal and Hackage/PVP source scope

This records a pinned source-only probe of Renovate
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3. The actual
Cabal extractor, Hackage datasource, PVP comparator and the real lookup
pipeline ran against bounded inert fixtures and process-local Hackage
JSON responses. `pvp-cabal-reference.py` compares all exact source
rows, not merely counts; no Haskell package, build, solver, external
registry request or actual repo operation occurred.

The actual extractor consumes `build-depends` fields at their literal
indentation, including multiline dependencies, and emits each stanza's
declaration. The default range strategy is `widen`. Contrary to the old
native exact `==M.m.p` adapter, both `==1.2.3` and `== 1.2.3` produced
`invalid-value` and no ordinary updates in the fixed source; `^>=`,
open-only bounds and unconstrained input also do not produce those
updates. A supported pair is `>=lower && <upper`, in either order with
whitespace variations. The pinned range parser is not anchored and
can accept a union prefix then silently lose later arms; a reviewed
finite native mode must hold unions/unsupported grammar instead of
recreating that loss.

PVP compares full dotted integer arrays lexicographically (a longer
equal prefix is newer), not padded three-field SemVer. The major is
the first **two** components and minor the third; patch is the rest.
The actual source uses `isSame('major')`, not the floating numeric
`getMajor` which aliases 1.1 and 1.10. The highest satisfying current
prefers nondeprecated observations, falling back to all if necessary;
no satisfying range is an invalid-value/no candidates and an empty
catalog produces a warning. `widen` changes only the reviewed upper
bound to `candidateMajorFirst.candidateMajorSecond+1`, preserving
lower bound and source-normalized comparator order, with separate
major/non-major buckets. The selected version and resulting manifest
constraint are distinct. Source `replace`, `bump` and `pin` differ;
only independently validated widening is a possible finite native
scope.

The exact default Hackage response route is
`https://hackage.haskell.org/package/widget.json`, a map of canonical
version labels to `normal`, `deprecated` or `unpreferred`. The actual
source retains unpreferred releases without the deprecated flag;
ignoreDeprecated depends on the resolved current release, so an
unconditional names-only filter is not equivalent. The datasource
also derives a changelog URL for each release and supplies no release
timestamp in this fixture. Trusted metadata response freshness and
missing release timestamps must not be conflated with release age.
No Cabal/Stack lock or dependency resolution is claimed.

## Verified finite native Hackage/PVP review

`inspect-hackage-pvp` is a separate read-only schema-1 command. It
binds one root `.cabal` file in a bounded supplied file roster, the
same exact base and package name, one actual `library` field with a
single literal `build-depends: PACKAGE RANGE`, and one independently
attested HTTP 200 response for the exact default Hackage package JSON
route. Both the supplied file-set canonical JSON hash and metadata
body hash/observation time are checked against the trusted request.
No registry fetch or package manager execution occurs. Alternate
project files, complete lock manifests, duplicate aliases, nonliteral
stanzas, multiple dependencies and unknown range syntax remain outside
this reviewed scope. A supplied file roster is not proof of the actual
committed Git tree; the preview has no publication authority.

The native version type compares canonical two-to-eight-component
nonnegative dotted integers directly, without padded SemVer or float
conversion. Components are within the exact upstream JS numeric range;
the next upper major boundary is checked for overflow. The first two
components decide major, third minor, the rest patch. Exact ordered
range union syntax is not approximated: only one nonempty bounded
inclusive-lower/exclusive-upper pair is admitted. The resolved current
is the highest nondeprecated satisfying release, with fallback to all
satisfying releases; `unpreferred` remains distinct but not deprecated.
The native review keeps separate highest eligible non-major and major
widening candidates, preserves lower bound and unmodified source bytes,
and reports the selected release independently from the new constraint.
For the exact finite canonical grammar these match the fixed source.
Empty catalog and no satisfying current produce separate no-update
outcomes. Stale response or a required positive minimum age with no
release timestamps holds the entire reviewed projection; optional age
and zero age do not invent timestamps. Artifact, full config, Pkg/
Cabal solver and execution status remain false.

Ordinary writes also hold known `cabal.project.freeze`,
`stack.yaml.lock` and `.cabal.freeze` artifacts, as well as possible
sibling/ancestor `cabal.project`, `cabal.project.local` and `stack.yaml`
owners. Actual committed owner checks prevent an omitted snapshot from
publishing stale ordinary manifest changes. This is a conservative
boundary, not the fixed source claiming a Cabal artifact worker. The
legacy synthetic exact Cabal/PVP and Hackage single-page adapters are
not complete source-compatible versioning or authority.

Verified fresh official Rust 1.101.0 selected 662/662 Nextest (16
environment skips), focused all-feature Clippy warnings denied.
Immutable native executable SHA-256
`cd73ec152097c967f4168dc8ea2dcb38e81d6a0afc8c86b0c3dcf2fa46b77f41`.
Actual source fixture: 30 profiles/32 declarations/21 updates and
eight ordering controls. Native 18 finite profiles/75 release rows,
15 exact proposed constraint and manifest-byte previews, 12 intentional
scope holds, 23 negative controls and three additional age/freshness
controls all matched. All 21 existing preview rows stayed identical.
No general PVP ranges, unsafe source parser quirks, Hackage live
access or actual Haskell package resolution was exercised.
